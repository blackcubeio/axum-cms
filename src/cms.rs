use std::convert::Infallible;
use std::sync::Arc;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::{Request, State};
use axum::http::header::{ACCEPT, CONTENT_TYPE, LINK, LOCATION, SET_COOKIE, VARY};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, Uri, Version};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::{IntoResponse, Response};
use axum::routing::MethodRouter;
use blackcube_dcore::{Dcore, Element};
use blackcube_ssr::{Handlers, Route, SpecialRoute, SsrRouting, XeoInjection};
use serde_json::Value;
use tower::ServiceExt;
use tower_http::catch_panic::CatchPanicLayer;
use tower_http::services::ServeDir;

use crate::context::{CmsContext, CmsLocale};
use crate::cookies::visit_cookie;
use crate::csrf::{CSRF_COOKIE_NAME, CSRF_PARAMETER_NAME, CsrfState, sent_token};
use crate::exception::CmsException;
use crate::handlers::{CmsElements, CmsHandlers, CmsRegistry, panic_response};
use crate::locale::{LOCALE_COOKIE_NAME, is_supported, requested_locale};
use crate::options::CmsOptions;
use crate::request_uri::request_uri;
use crate::settings::{CmsSettings, CmsSettingsError};

/// The body of a request is read up to this size to find the CSRF token of a form: the default limit of axum.
const BODY_LIMIT: usize = 2 * 1024 * 1024;

pub(crate) struct CmsContent {
    pub dcore: Dcore,
    pub options: CmsOptions,
    pub routing: SsrRouting,
    pub handlers: Handlers<MethodRouter>,
    pub served: Vec<(String, CmsElements)>,
    pub default_error: Option<MethodRouter>,
}

/// THE CMS OF AN APPLICATION: built once when it starts, mounted on its router.
///
/// For each request it opens the scope of dcore, checks the CSRF token of a request that changes something, reads
/// the language of the visitor, and looks for what answers the address: a redirection, a document the site writes by
/// itself (`robots.txt`, `sitemap.xml`, `llms.txt`, `llms-full.txt`, `*.md`), or a page — the handler its type names.
/// An address that is not for the CMS goes on to the routes of the application.
///
/// An error — a `CmsException`, any error a handler returns with `?`, a handler that panics — is answered as the PHP
/// answers an exception: by the error page of the CMS for its status, else by the error handler by default of the
/// application, else by the status alone.
#[derive(Clone)]
pub struct Cms {
    pub(crate) content: Arc<CmsContent>,
}

/// What is kept of a request to ask for the page of its error once the request itself is consumed.
#[derive(Clone)]
struct RequestHead {
    method: Method,
    uri: Uri,
    version: Version,
    headers: HeaderMap,
}

impl Cms {
    /// * `dcore` — the CMS, with the connection of the application
    /// * `options` — what the application tells the CMS about its pages
    /// * `handlers` — the handlers of the application, with its state (`CmsHandlers::with_state()`)
    pub fn new(dcore: Dcore, options: CmsOptions, handlers: CmsHandlers<()>) -> Cms {
        let CmsRegistry {
            handlers,
            served,
            default_error,
        } = handlers.into_registry();
        let routing = SsrRouting::new()
            .with_excluded_prefixes(options.left_prefixes())
            .with_special_paths(options.special_paths.clone());

        Cms {
            content: Arc::new(CmsContent {
                dcore,
                options,
                routing,
                handlers,
                served,
                default_error,
            }),
        }
    }

    /// The CMS on the settings of the application: the connection of dcore, its two filesystems (`@blfs`, `@bltmp`)
    /// and its cache of files are built from them, and the folder of the derived files is served under its URL.
    ///
    /// * `settings` — what is not given is read from the environment
    /// * `options` — what the application tells the CMS about its pages; its `cache_folder` is the one of the settings
    /// * `handlers` — the handlers of the application, with its state (`CmsHandlers::with_state()`)
    pub async fn from_settings(
        settings: &CmsSettings,
        options: CmsOptions,
        handlers: CmsHandlers<()>,
    ) -> Result<Cms, CmsSettingsError> {
        let dcore = settings.dcore().await?;

        Ok(Cms::new(dcore, settings.options(options), handlers))
    }

    pub fn dcore(&self) -> &Dcore {
        &self.content.dcore
    }

    /// Mounts the CMS on the router of the application: every request goes through it, an address nothing answers
    /// is a 404 and a route that panics a 500, both answered as any error. The routes of the application are the
    /// ones of `router`.
    ///
    /// With a `cache_folder`, the derived files are served under its URL; one that is not there is a 404 as any other.
    pub fn mount(&self, router: Router) -> Router {
        let router = match self.content.options.cache_route() {
            Some((route, folder)) => {
                let missing = tower::service_fn(|_request: Request| async {
                    Ok::<_, Infallible>(not_found().await.into_response())
                });
                let derived_files = ServeDir::new(folder)
                    .append_index_html_on_directories(false)
                    .call_fallback_on_method_not_allowed(true)
                    .fallback(missing);

                router.nest_service(&route, derived_files)
            }
            None => router,
        };

        router
            .fallback(not_found)
            .layer(CatchPanicLayer::custom(panic_response))
            .layer(from_fn_with_state(self.clone(), cms_routing))
    }

    async fn respond(&self, request: Request, next: Next) -> Response {
        let uri = request_uri(&request);
        let is_secure = uri.scheme == "https";
        let (parts, body) = request.into_parts();
        let head = RequestHead {
            method: parts.method.clone(),
            uri: parts.uri.clone(),
            version: parts.version,
            headers: parts.headers.clone(),
        };
        let mut context = CmsContext {
            scope: self.content.dcore.scope(None),
            uri,
            locale: None,
            element: None,
            xeo: None,
            exception: None,
            csrf: Arc::new(CsrfState::of(&parts.headers)),
        };
        let mut locale_cookie = None;
        let answered = self.answer(parts, body, next, &mut context, &mut locale_cookie).await;
        let mut response = answered.unwrap_or_else(CmsException::into_response);
        let exception = response.extensions().get::<CmsException>().cloned();

        if let Some(exception) = exception {
            response = self.error_page(head, &context, exception, response).await;
        }

        let switched = response
            .extensions()
            .get::<CmsLocale>()
            .and_then(|locale| locale.0.clone());

        if let Some(language_id) = switched {
            match is_supported(&context.scope, &language_id).await {
                Ok(true) => locale_cookie = Some(language_id),
                Ok(false) => {}
                Err(error) => tracing::error!("The language {language_id} was not kept: {error}"),
            }
        }

        let cookies = [
            context.csrf.issued().map(|token| (CSRF_COOKIE_NAME, token)),
            locale_cookie.map(|locale| (LOCALE_COOKIE_NAME, locale)),
        ];

        for (name, value) in cookies.into_iter().flatten() {
            if let Some(cookie) = visit_cookie(name, &value, is_secure) {
                response.headers_mut().append(SET_COOKIE, cookie);
            }
        }

        response
    }

    /// What answers the request: the CMS, or the routes of the application.
    async fn answer(
        &self,
        mut parts: Parts,
        body: Body,
        next: Next,
        context: &mut CmsContext,
        locale_cookie: &mut Option<String>,
    ) -> Result<Response, CmsException> {
        let options = &self.content.options;
        let body = checked_body(&parts, body, &context.csrf).await?;

        if options.locale == true {
            let given = parts
                .extensions
                .get::<CmsLocale>()
                .and_then(|given| given.0.clone())
                .or(options.default_locale.clone());

            context.locale = requested_locale(&context.scope, &parts.headers, given).await?;
        }

        let route = self
            .content
            .routing
            .find(&context.scope, &self.content.handlers, &context.uri)
            .await?;

        match route {
            None => {
                parts.extensions.insert(context.clone());

                Ok(next.run(Request::from_parts(parts, body)).await)
            }
            Some(Route::Redirect { url, status }) => redirection(&url, status),
            Some(Route::Special(special)) => self.special_text(&special, context).await,
            Some(Route::Page {
                element,
                handler,
                no_language,
            }) => {
                self.page(parts, body, element, handler, no_language, context, locale_cookie)
                    .await
            }
        }
    }

    /// A document the site writes by itself: 200 with its type, 404 without a body when there is none.
    async fn special_text(&self, special: &SpecialRoute, context: &CmsContext) -> Result<Response, CmsException> {
        let text = special
            .text(&context.scope, &context.uri, context.locale.as_deref())
            .await?;

        match text {
            None => Ok(StatusCode::NOT_FOUND.into_response()),
            Some(text) => {
                let mut response = text.content.into_response();

                response
                    .headers_mut()
                    .insert(CONTENT_TYPE, HeaderValue::from_static(text.content_type));
                if let Some(vary) = text.vary {
                    response.headers_mut().insert(VARY, HeaderValue::from_static(vary));
                }

                Ok(response)
            }
        }
    }

    /// The page of an element: its language becomes the one of the request, its SEO data are built, its handler
    /// answers, and its markdown version is announced.
    ///
    /// The page of a Content or of a Tag answers its markdown version when the `Accept` header asks for it
    /// (`SsrRouting::negotiated_markdown()`): its handler answers first, and a redirection it answers is what the
    /// caller receives. Otherwise the document of `{path}.md` is answered in its place, and the answer carries
    /// `Vary: Accept`. An error is left to its error page.
    async fn page(
        &self,
        mut parts: Parts,
        body: Body,
        element: Element,
        handler: &MethodRouter,
        no_language: bool,
        context: &mut CmsContext,
        locale_cookie: &mut Option<String>,
    ) -> Result<Response, CmsException> {
        let options = &self.content.options;
        let slug_id = element.slug_id();

        if let (true, false, Some(language_id)) = (options.locale, no_language, element.language_id())
            && is_supported(&context.scope, language_id).await? == true
        {
            context.locale = Some(language_id.to_owned());
            *locale_cookie = Some(language_id.to_owned());
        }
        if let (true, Some(slug_id)) = (options.xeo, slug_id) {
            let mut injection = XeoInjection::of_slug(&context.scope, slug_id, context.uri.clone()).await?;

            if options.md_alternate == true {
                injection = injection.with_markdown_alternate();
            }
            if let Some(transformer) = &options.json_ld_transformer {
                injection.json_ld = transformer(std::mem::take(&mut injection.json_ld));
            }
            context.xeo = Some(injection);
        }
        context.element = Some(element);
        parts.extensions.insert(context.clone());

        let accept = accept_line(&parts.headers);
        let mut response = dispatch(handler, Request::from_parts(parts, body)).await;
        let markdown_url = match options.md_alternate == true && slug_id.is_some() {
            true => context.uri.markdown_url(),
            false => None,
        };
        let link = markdown_url
            .and_then(|url| HeaderValue::from_str(&format!("<{url}>; rel=\"alternate\"; type=\"text/markdown\"")).ok());

        let is_failure = response.extensions().get::<CmsException>().is_some();

        if let (Some(link), false) = (link, is_failure) {
            response.headers_mut().append(LINK, link);
        }
        if slug_id.is_some() && is_failure == false && response.status().is_redirection() == false {
            if let Some(markdown) = self.content.routing.negotiated_markdown(&context.uri, &accept) {
                response = self.special_text(&markdown, context).await?;
            }
            response.headers_mut().append(VARY, HeaderValue::from_static("Accept"));
        }

        Ok(response)
    }

    /// What answers an error, as the PHP does: the error page of the CMS, else the error handler by default of the
    /// application, else what was answered — the status alone. An error page that fails itself is logged, as is a
    /// 500 nothing renders.
    async fn error_page(
        &self,
        head: RequestHead,
        context: &CmsContext,
        exception: CmsException,
        answered: Response,
    ) -> Response {
        let cms_page = self.cms_error_page(head.clone(), context, exception.clone()).await;
        let page = match cms_page {
            Ok(Some(page)) => Some(page),
            Ok(None) => None,
            Err(failure) => {
                tracing::error!("CMS error handler failed, default error page used instead: {failure}");

                None
            }
        };
        let page = match page {
            Some(page) => Some(page),
            None => self.default_error_page(head, context, exception.clone()).await,
        };

        match page {
            Some(page) => page,
            None => {
                if exception.is_server_error() == true {
                    tracing::error!("{}: {exception}", exception.status());
                }

                answered
            }
        }
    }

    /// The handler of the status, with the first element of its type — in the language of the request first, then
    /// in any —, the error and the status. `None` without a handler or without an element.
    async fn cms_error_page(
        &self,
        head: RequestHead,
        context: &CmsContext,
        exception: CmsException,
    ) -> Result<Option<Response>, CmsException> {
        let status = exception.status();
        let page = self
            .content
            .handlers
            .error_page(&context.scope, status.as_u16(), context.locale.as_deref())
            .await?;

        match page {
            None => Ok(None),
            Some((handler, element)) => {
                let mut page_context = context.clone();

                page_context.xeo = match self.content.options.xeo {
                    true => Some(XeoInjection::of_element(&element, context.uri.clone())),
                    false => None,
                };
                page_context.element = Some(element);
                page_context.exception = Some(exception);

                let mut response = dispatch(handler, head.request(page_context)).await;
                let failure = response.extensions().get::<CmsException>().cloned();

                match failure {
                    Some(failure) => Err(failure),
                    None => {
                        *response.status_mut() = status;

                        Ok(Some(response))
                    }
                }
            }
        }
    }

    /// The error handler by default of the application, given the error and no element. `None` when the application
    /// gave none, or when it fails itself — which is logged.
    async fn default_error_page(
        &self,
        head: RequestHead,
        context: &CmsContext,
        exception: CmsException,
    ) -> Option<Response> {
        let status = exception.status();

        match &self.content.default_error {
            None => None,
            Some(handler) => {
                let mut page_context = context.clone();

                page_context.element = None;
                page_context.xeo = None;
                page_context.exception = Some(exception);

                let mut response = dispatch(handler, head.request(page_context)).await;
                let failure = response.extensions().get::<CmsException>().cloned();

                match failure {
                    Some(failure) => {
                        tracing::error!("Default error handler failed, status answered alone: {failure}");

                        None
                    }
                    None => {
                        *response.status_mut() = status;

                        Some(response)
                    }
                }
            }
        }
    }
}

impl RequestHead {
    /// The request of an error page: the one that failed, without its body, with what the page is given.
    fn request(self, context: CmsContext) -> Request {
        let mut request = Request::new(Body::empty());

        *request.method_mut() = self.method;
        *request.uri_mut() = self.uri;
        *request.version_mut() = self.version;
        *request.headers_mut() = self.headers;
        request.extensions_mut().insert(context);

        request
    }
}

/// The CMS as a middleware of axum, for an application that mounts it itself:
/// `router.layer(from_fn_with_state(cms, cms_routing))`. `Cms::mount()` does it, and answers 404 for the addresses
/// nothing answers.
pub async fn cms_routing(State(cms): State<Cms>, request: Request, next: Next) -> Response {
    cms.respond(request, next).await
}

async fn not_found() -> CmsException {
    CmsException::of(StatusCode::NOT_FOUND)
}

async fn dispatch(handler: &MethodRouter, request: Request) -> Response {
    let Ok(response) = handler.clone().oneshot(request).await;

    response
}

/// The `Accept` header of a request in one line, as PSR-7 gives it: its values joined by a comma.
fn accept_line(headers: &HeaderMap) -> String {
    headers
        .get_all(ACCEPT)
        .iter()
        .map(|value| String::from_utf8_lossy(value.as_bytes()))
        .collect::<Vec<_>>()
        .join(", ")
}

/// A redirection written on a slug: its status, its target as it is written, no body.
fn redirection(url: &str, status: u16) -> Result<Response, CmsException> {
    let status = StatusCode::from_u16(status);
    let location = HeaderValue::from_str(url);

    match (status, location) {
        (Ok(status), Ok(location)) => {
            let mut response = status.into_response();

            response.headers_mut().insert(LOCATION, location);

            Ok(response)
        }
        _ => Err(CmsException::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("The redirection to {url} cannot be answered"),
        )),
    }
}

/// The body of the request, once its CSRF token is checked. `GET`, `HEAD` and `OPTIONS` carry none; any other
/// request without the token of the visitor is refused: 422.
async fn checked_body(parts: &Parts, body: Body, csrf: &CsrfState) -> Result<Body, CmsException> {
    let is_safe = [Method::GET, Method::HEAD, Method::OPTIONS].contains(&parts.method);

    match is_safe {
        true => Ok(body),
        false => {
            let (field, body) = csrf_field(parts, body).await?;
            let sent = sent_token(field, &parts.headers);

            match csrf.is_valid(sent.as_deref()) {
                true => Ok(body),
                false => Err(CmsException::of(StatusCode::UNPROCESSABLE_ENTITY)),
            }
        }
    }
}

/// The `_csrf` field of a form or of a JSON body, and the body put back for the handler. Any other body is left
/// unread: its token travels in the header.
async fn csrf_field(parts: &Parts, body: Body) -> Result<(Option<String>, Body), CmsException> {
    let content_type = parts
        .headers
        .get(CONTENT_TYPE)
        .and_then(|content_type| content_type.to_str().ok())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let is_form = content_type.starts_with("application/x-www-form-urlencoded");
    let is_json = content_type.starts_with("application/json");

    match is_form || is_json {
        false => Ok((None, body)),
        true => {
            let bytes = to_bytes(body, BODY_LIMIT)
                .await
                .map_err(|_| CmsException::of(StatusCode::PAYLOAD_TOO_LARGE))?;
            let field = match is_json {
                true => serde_json::from_slice::<Value>(&bytes)
                    .ok()
                    .and_then(|json| json.get(CSRF_PARAMETER_NAME).and_then(Value::as_str).map(str::to_owned)),
                false => {
                    let mut fields = form_urlencoded::parse(&bytes)
                        .filter(|(name, _)| name == CSRF_PARAMETER_NAME)
                        .map(|(_, value)| value.into_owned());

                    match (fields.next(), fields.next()) {
                        (Some(field), None) => Some(field),
                        _ => None,
                    }
                }
            };

            Ok((field, Body::from(bytes)))
        }
    }
}
