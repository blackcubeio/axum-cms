//! One request through a real axum router with the CMS mounted on it, against the answers of the middleware of the
//! PHP on the same site (`php-ssr.json`): the pages, the redirections, the documents of the special routes byte for
//! byte; then the language, the CSRF token, the error pages and the types written at start. No mock.

mod support;

use axum::body::{Body, to_bytes};
use axum::extract::Request;
use axum::http::header::{ACCEPT, CONTENT_TYPE, COOKIE, HOST, LOCATION, SET_COOKIE};
use axum::http::{Method, StatusCode};
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Json, Router};
use axum_cms::{
    CSRF_HEADER_NAME, Cms, CmsCacheFolder, CmsContent, CmsElement, CmsException, CmsHandlers, CmsLocale, CmsOptions,
    CmsScope, CmsSlug, CmsTag, CmsUri, CmsXeo, CsrfToken, type_name,
};
use blackcube_dcore::Element;
use blackcube_dcore::models::r#type;
use blackcube_ssr::supported_language_ids;
use sea_orm::ColumnTrait;
use serde_json::{Value, json};
use support::{MeasuredSite, TABLE_PREFIX, execute, insert_rows};
use tower::ServiceExt;

/// The handler of the pages of the site: what it is given, in JSON.
async fn show_page(
    CmsElement(element): CmsElement,
    CmsLocale(locale): CmsLocale,
    CmsXeo(xeo): CmsXeo,
    CmsSlug(slug): CmsSlug,
    exception: Option<CmsException>,
) -> Json<Value> {
    let kind = match element {
        Element::Content(_) => "Content",
        Element::Tag(_) => "Tag",
    };

    Json(json!({
        "element": [kind, element.name()],
        "locale": locale,
        "hasXeo": xeo.as_ref().is_some_and(|xeo| xeo.xeo.is_some()),
        "announcesMarkdown": xeo.is_some_and(|xeo| xeo.markdown_alternate),
        "slug": slug.map(|slug| slug.path),
        "hasException": exception.is_some(),
    }))
}

/// The handler of the page of an error: the element of its type, the error, the language of the request.
async fn show_error(
    CmsContent(content): CmsContent,
    CmsLocale(locale): CmsLocale,
    CmsXeo(xeo): CmsXeo,
    exception: CmsException,
) -> Json<Value> {
    Json(json!({
        "error": content.name,
        "status": exception.status().as_u16(),
        "message": exception.message(),
        "locale": locale,
        "hasXeo": xeo.is_some(),
    }))
}

/// An error handler that fails itself.
async fn show_broken_error() -> CmsException {
    CmsException::new(StatusCode::INTERNAL_SERVER_ERROR, "the error page is broken")
}

/// A handler that asks for a tag: it fails on a content.
async fn show_tag(CmsTag(tag): CmsTag) -> Json<Value> {
    Json(json!({ "tag": tag.name }))
}

/// A page with a form: the token to write in it on a `GET`, the body it is sent on a `POST`.
async fn show_form(method: Method, CsrfToken(token): CsrfToken, body: String) -> Json<Value> {
    Json(json!({ "method": method.as_str(), "token": token, "body": body }))
}

/// Routes of the application, beside the CMS.
async fn ping(CmsScope(scope): CmsScope, CmsUri(uri): CmsUri, CmsLocale(locale): CmsLocale) -> Json<Value> {
    let languages = supported_language_ids(&scope).await.expect("the languages");

    Json(
        json!({ "languages": languages, "scheme": uri.scheme, "hostname": uri.hostname, "path": uri.path, "locale": locale }),
    )
}

async fn forbidden() -> CmsException {
    CmsException::new(StatusCode::FORBIDDEN, "not for you")
}

/// A route that fails on an error of its own: `?` is enough.
async fn broken() -> Result<String, CmsException> {
    let read = std::fs::read_to_string("/nowhere/at/all")?;

    Ok(read)
}

async fn panicking() -> String {
    panic!("the route panicked")
}

/// The error handler by default of the application: the error, without an element.
async fn show_default_error(exception: CmsException, CmsLocale(locale): CmsLocale) -> Json<Value> {
    Json(json!({ "default": exception.status().as_u16(), "message": exception.message(), "locale": locale }))
}

/// An error handler by default that fails itself: it asks for an element it is not given.
async fn show_broken_default_error(CmsElement(_element): CmsElement) -> StatusCode {
    StatusCode::OK
}

/// A language switch: the language is returned with the answer.
async fn switch_language(axum::extract::Path(language): axum::extract::Path<String>) -> (CmsLocale, StatusCode) {
    (CmsLocale(Some(language)), StatusCode::NO_CONTENT)
}

/// A page that sends its visitor somewhere else, as a handler decides it.
async fn redirect_page() -> (StatusCode, [(axum::http::HeaderName, &'static str); 1]) {
    (StatusCode::FOUND, [(LOCATION, "/about")])
}

async fn teapot() -> StatusCode {
    StatusCode::IM_A_TEAPOT
}

async fn save(body: String) -> String {
    body
}

fn handlers() -> CmsHandlers {
    CmsHandlers::new()
        .page("page", show_page)
        .content_page("form", show_form)
        .tag_page("tag-only", show_tag)
        .error("not-found", 404, show_error)
        .error("client-error", 400..=499, show_error)
        .error("failure", 500..=599, show_broken_error)
}

fn options(xeo: bool, md_alternate: bool) -> CmsOptions {
    CmsOptions {
        excluded_prefixes: vec!["admin/".to_owned(), "api/".to_owned()],
        xeo,
        md_alternate,
        ..CmsOptions::default()
    }
}

fn application(site: &MeasuredSite, options: CmsOptions) -> (Cms, Router) {
    application_of(site, options, handlers())
}

fn application_of(site: &MeasuredSite, options: CmsOptions, handlers: CmsHandlers) -> (Cms, Router) {
    let cms = Cms::new(site.dcore.clone(), options, handlers);
    let routes = Router::new()
        .route("/api/ping", get(ping))
        .route("/api/broken", get(broken))
        .route("/api/panic", get(panicking))
        .route("/api/language/{language}", get(switch_language))
        .route("/api/forbidden", get(forbidden))
        .route("/api/teapot", get(teapot))
        .route("/api/save", post(save));

    (cms.clone(), cms.mount(routes))
}

/// The request of a visitor behind a proxy, from the URL it typed.
fn request(method: Method, url: &str) -> Request {
    let (scheme, rest) = url.split_once("://").expect("a URL");
    let (host, path) = rest.split_once('/').expect("a path");

    Request::builder()
        .method(method)
        .uri(format!("/{path}"))
        .header(HOST, host)
        .header("x-forwarded-proto", scheme)
        .body(Body::empty())
        .expect("a request")
}

fn header_name(name: &str) -> String {
    name.split('-')
        .map(|word| {
            let (first, rest) = word.split_at(1);

            format!("{}{rest}", first.to_uppercase())
        })
        .collect::<Vec<_>>()
        .join("-")
}

/// The headers of an answer in the form of the measure, the cookies and the length left out.
fn headers_of(response: &Response) -> Value {
    let headers: Vec<Value> = response
        .headers()
        .iter()
        .filter(|(name, _)| ["content-length", "set-cookie"].contains(&name.as_str()) == false)
        .map(|(name, value)| json!([header_name(name.as_str()), value.to_str().expect("a text")]))
        .collect();

    json!(headers)
}

fn cookies_of(response: &Response) -> Vec<String> {
    response
        .headers()
        .get_all(SET_COOKIE)
        .iter()
        .map(|cookie| cookie.to_str().expect("a text").to_owned())
        .collect()
}

async fn body_of(response: Response) -> String {
    let bytes = to_bytes(response.into_body(), usize::MAX).await.expect("a body");

    String::from_utf8(bytes.to_vec()).expect("a text")
}

async fn json_of(response: Response) -> Value {
    serde_json::from_str(&body_of(response).await).expect("a JSON")
}

/// Replays the requests of one configuration of the measure.
async fn compare_requests(site: &MeasuredSite, configuration: &str, xeo: bool, md_alternate: bool) -> usize {
    let (_, application) = application(site, options(xeo, md_alternate));
    let requests = site.measured["process"][configuration]
        .as_object()
        .expect("the requests");

    for (name, expected) in requests {
        let mut asked = request(Method::GET, expected["url"].as_str().expect("a URL"));

        if let Some(locale) = expected["locale"].as_str() {
            asked.extensions_mut().insert(CmsLocale(Some(locale.to_owned())));
        }

        let response = application.clone().oneshot(asked).await.expect("an answer");
        let is_page = expected["headers"][0][1] == "application/json";
        let mut expected_headers = expected["headers"].as_array().expect("the headers").clone();

        // The measure was taken before a page was negotiated: blackcube/ssr adds the header to a page since then
        // (`tests/Integration/MarkdownNegotiationCest.php`)
        if is_page == true {
            expected_headers.push(json!(["Vary", "Accept"]));
        }

        assert_eq!(response.status().as_u16(), expected["status"], "{configuration} {name}");
        assert_eq!(headers_of(&response), json!(expected_headers), "{configuration} {name}");
        match (is_page, expected["body"] == "next") {
            (true, _) => {
                let measured: Value = serde_json::from_str(expected["body"].as_str().expect("a body")).expect("a JSON");
                let page = json_of(response).await;

                if let Some(measured_name) = measured["element"][1].as_str() {
                    assert_eq!(page["element"][1], measured_name, "{configuration} {name}");
                }
                assert_eq!(
                    page["hasXeo"],
                    measured["xeo"].is_null() == false,
                    "{configuration} {name}"
                );
                assert_eq!(page["announcesMarkdown"], xeo && md_alternate, "{configuration} {name}");
                assert_eq!(page["hasException"], false, "{configuration} {name}");
            }
            (false, true) => assert_eq!(body_of(response).await, "", "{configuration} {name}"),
            (false, false) => assert_eq!(body_of(response).await, expected["body"], "{configuration} {name}"),
        }
    }

    requests.len()
}

#[tokio::test]
async fn a_request_is_answered_as_the_php_does() {
    let site = MeasuredSite::write().await;

    assert_eq!(compare_requests(&site, "full", true, true).await, 34);
    assert!(compare_requests(&site, "bare", false, false).await > 0);
    assert!(compare_requests(&site, "xeoOnly", true, false).await > 0);
    assert!(compare_requests(&site, "mdOnly", false, true).await > 0);
}

#[tokio::test]
async fn the_routes_of_the_application_are_given_the_scope_the_address_and_the_language() {
    let site = MeasuredSite::write().await;
    let (_, application) = application(&site, options(true, true));
    let mut asked = request(Method::GET, "https://www.site.test:8443/api/ping?x=1");

    asked.headers_mut().insert(
        "x-forwarded-host",
        "public.site.test:443, inner".parse().expect("a header"),
    );
    asked
        .headers_mut()
        .insert(COOKIE, "other=1; locale=fr".parse().expect("a header"));

    let response = application.clone().oneshot(asked).await.expect("an answer");

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(cookies_of(&response), Vec::<String>::new());
    assert_eq!(
        json_of(response).await,
        json!({ "languages": ["fr"], "scheme": "https", "hostname": "public.site.test", "path": "/api/ping", "locale": "fr" })
    );

    let written_by_hand = application
        .clone()
        .oneshot(request(Method::GET, "https://www.site.test/api/teapot"))
        .await
        .expect("an answer");

    assert_eq!(written_by_hand.status(), StatusCode::IM_A_TEAPOT);
    assert_eq!(body_of(written_by_hand).await, "");
}

#[tokio::test]
async fn the_language_is_the_one_of_the_page_then_the_one_the_visitor_keeps() {
    let site = MeasuredSite::write().await;
    let default_english = CmsOptions {
        default_locale: Some("en".to_owned()),
        ..options(true, true)
    };
    let (_, application) = application(&site, default_english.clone());
    let french_page = application
        .clone()
        .oneshot(request(Method::GET, "https://www.site.test/a-propos"))
        .await
        .expect("an answer");

    assert_eq!(
        cookies_of(&french_page),
        ["locale=fr; HttpOnly; SameSite=Lax; Secure; Path=/"]
    );
    assert_eq!(json_of(french_page).await["locale"], "fr");

    // English is a language of the site that is not active: its page does not set it.
    let english_page = application
        .clone()
        .oneshot(request(Method::GET, "http://www.site.test/about"))
        .await
        .expect("an answer");

    assert_eq!(cookies_of(&english_page), Vec::<String>::new());
    assert_eq!(json_of(english_page).await["locale"], "en");

    let mut kept_unknown = request(Method::GET, "http://www.site.test/api/ping");

    kept_unknown
        .headers_mut()
        .insert(COOKIE, "locale=de".parse().expect("a header"));
    assert_eq!(
        json_of(application.clone().oneshot(kept_unknown).await.expect("an answer")).await["locale"],
        "en"
    );

    // the language of the browser when the site handles it, after the one the visitor kept
    let ask_in = async |accepted: &str, kept: Option<&str>| {
        let mut asked = request(Method::GET, "http://www.site.test/api/ping");

        asked
            .headers_mut()
            .insert("accept-language", accepted.parse().expect("a header"));
        if let Some(kept) = kept {
            asked
                .headers_mut()
                .insert(COOKIE, format!("locale={kept}").parse().expect("a header"));
        }

        json_of(application.clone().oneshot(asked).await.expect("an answer")).await["locale"].clone()
    };

    assert_eq!(ask_in("fr-FR,fr;q=0.9,en;q=0.8", None).await, "fr");
    assert_eq!(ask_in("en-GB;q=0.5, fr;q=0.9", None).await, "fr");
    assert_eq!(ask_in("de-DE,de;q=0.9", None).await, "en");
    assert_eq!(ask_in("de", Some("fr")).await, "fr");

    let unsecured_page = application
        .clone()
        .oneshot(request(Method::GET, "http://www.site.test/a-propos"))
        .await
        .expect("an answer");

    assert_eq!(
        cookies_of(&unsecured_page),
        ["locale=fr; HttpOnly; SameSite=Lax; Path=/"]
    );

    // a language switch keeps a language the site handles, and ignores another
    let switched = application
        .clone()
        .oneshot(request(Method::GET, "https://www.site.test/api/language/fr"))
        .await
        .expect("an answer");

    assert_eq!(switched.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        cookies_of(&switched),
        ["locale=fr; HttpOnly; SameSite=Lax; Secure; Path=/"]
    );

    let ignored = application
        .clone()
        .oneshot(request(Method::GET, "https://www.site.test/api/language/en"))
        .await
        .expect("an answer");

    assert_eq!(cookies_of(&ignored), Vec::<String>::new());

    let (_, without_language) = application_without_language(&site, default_english);
    let unread = without_language
        .clone()
        .oneshot(request(Method::GET, "https://www.site.test/a-propos"))
        .await
        .expect("an answer");

    assert_eq!(cookies_of(&unread), Vec::<String>::new());
    assert_eq!(json_of(unread).await["locale"], Value::Null);
}

#[tokio::test]
async fn a_page_whose_type_carries_no_language_leaves_the_language_of_the_request() {
    let site = MeasuredSite::write().await;
    let default_english = CmsOptions {
        default_locale: Some("en".to_owned()),
        ..options(true, true)
    };

    execute(
        site.dcore.database(),
        &format!("UPDATE `{TABLE_PREFIX}types` SET `noLanguage` = 1"),
    )
    .await;

    let (_, application) = application(&site, default_english);
    let french_page = application
        .clone()
        .oneshot(request(Method::GET, "https://www.site.test/a-propos"))
        .await
        .expect("an answer");

    // the page is in French: without `noLanguage` it sets `fr` and writes the cookie
    assert_eq!(cookies_of(&french_page), Vec::<String>::new());
    assert_eq!(json_of(french_page).await["locale"], "en");

    let mut asked_in_french = request(Method::GET, "https://www.site.test/about");

    asked_in_french
        .headers_mut()
        .insert("accept-language", "fr-FR,fr;q=0.9".parse().expect("a header"));

    let asked_in_french = application.clone().oneshot(asked_in_french).await.expect("an answer");

    assert_eq!(cookies_of(&asked_in_french), Vec::<String>::new());
    assert_eq!(json_of(asked_in_french).await["locale"], "fr");
}

fn application_without_language(site: &MeasuredSite, options: CmsOptions) -> (Cms, Router) {
    application(
        site,
        CmsOptions {
            locale: false,
            ..options
        },
    )
}

/// The site with a page that holds a form (`/formulaire`), and a tag page whose handler takes tags only.
async fn write_form_page(site: &MeasuredSite) {
    let database = site.dcore.database();
    let created = "2026-01-01 00:00:00";

    insert_rows(
        database,
        "types",
        &[json!({"id": 901, "name": "Form", "handler": "form", "dateCreate": created})],
    )
    .await;
    execute(
        database,
        &format!("UPDATE `{TABLE_PREFIX}contents` SET `typeId` = 901 WHERE `id` = 11"),
    )
    .await;
}

#[tokio::test]
async fn a_request_that_changes_something_carries_the_csrf_token() {
    let site = MeasuredSite::write().await;

    write_form_page(&site).await;

    let (_, application) = application(&site, options(false, false));
    let first = application
        .clone()
        .oneshot(request(Method::GET, "https://www.site.test/bare"))
        .await
        .expect("an answer");
    let cookies = cookies_of(&first);
    let csrf_cookie = cookies
        .iter()
        .find(|cookie| cookie.starts_with("csrf="))
        .expect("the cookie of the token")
        .clone();
    let token = csrf_cookie
        .strip_prefix("csrf=")
        .and_then(|cookie| cookie.split(';').next())
        .expect("a token")
        .to_owned();
    let masked_token = json_of(first).await["token"]
        .as_str()
        .expect("a masked token")
        .to_owned();
    let send = async |content_type: Option<&str>, body: String, header: Option<&str>, cookie: Option<&str>| {
        let mut asked = request(Method::POST, "https://www.site.test/bare");

        if let Some(content_type) = content_type {
            asked
                .headers_mut()
                .insert(CONTENT_TYPE, content_type.parse().expect("a header"));
        }
        if let Some(header) = header {
            asked
                .headers_mut()
                .insert(CSRF_HEADER_NAME, header.parse().expect("a header"));
        }
        if let Some(cookie) = cookie {
            asked
                .headers_mut()
                .insert(COOKIE, format!("csrf={cookie}").parse().expect("a header"));
        }
        *asked.body_mut() = Body::from(body);

        application.clone().oneshot(asked).await.expect("an answer")
    };
    let form = "application/x-www-form-urlencoded";

    assert_eq!(
        csrf_cookie,
        format!("csrf={token}; HttpOnly; SameSite=Lax; Secure; Path=/")
    );
    assert_eq!(token.len(), 32);
    assert_eq!(masked_token.len(), 88);

    // the token of a form, the body still there for the handler
    let posted_form = format!("name=Ada&_csrf={masked_token}");
    let accepted = send(Some(form), posted_form.clone(), None, Some(&token)).await;

    assert_eq!(accepted.status(), StatusCode::OK);
    assert_eq!(
        cookies_of(&accepted)
            .iter()
            .filter(|cookie| cookie.starts_with("csrf="))
            .count(),
        0
    );

    let accepted = json_of(accepted).await;

    assert_eq!(accepted["method"], "POST");
    assert_eq!(accepted["body"], posted_form);
    assert!(accepted["token"] != masked_token);

    // in a JSON body, in the header, with an empty field
    let json_body = json!({ "name": "Ada", "_csrf": masked_token }).to_string();

    assert_eq!(
        send(Some("application/json"), json_body, None, Some(&token))
            .await
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        send(None, String::new(), Some(&masked_token), Some(&token))
            .await
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        send(Some(form), "_csrf=".to_owned(), Some(&masked_token), Some(&token))
            .await
            .status(),
        StatusCode::OK
    );

    // nothing sent, the raw token, a field written twice, no cookie, a cookie that is not a token
    let refused = send(Some(form), "name=Ada".to_owned(), None, Some(&token)).await;

    assert_eq!(refused.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body_of(refused).await, "");
    assert_eq!(
        send(Some(form), format!("_csrf={token}"), None, Some(&token))
            .await
            .status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        send(
            Some(form),
            format!("_csrf={masked_token}&_csrf={masked_token}"),
            None,
            Some(&token)
        )
        .await
        .status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        send(Some(form), posted_form.clone(), None, None).await.status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        send(Some(form), posted_form.clone(), None, Some("not-a-token"))
            .await
            .status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );

    // the routes of the application too
    let mut saved = request(Method::POST, "https://www.site.test/api/save");

    saved
        .headers_mut()
        .insert(CSRF_HEADER_NAME, masked_token.parse().expect("a header"));
    saved
        .headers_mut()
        .insert(COOKIE, format!("csrf={token}").parse().expect("a header"));
    *saved.body_mut() = Body::from("kept");

    let saved = application.clone().oneshot(saved).await.expect("an answer");

    assert_eq!(saved.status(), StatusCode::OK);
    assert_eq!(body_of(saved).await, "kept");
    assert_eq!(
        application
            .clone()
            .oneshot(request(Method::POST, "https://www.site.test/api/save"))
            .await
            .expect("an answer")
            .status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
}

/// The site with the elements of its error pages: a content of the type `not-found` in French, one of the type
/// `client-error`, one of the type `failure`.
async fn write_error_pages(site: &MeasuredSite) {
    let database = site.dcore.database();
    let created = "2026-01-01 00:00:00";
    let rows = site.rows["tables"]["contents"].as_array().expect("the contents");
    let error_content = |id: i64, name: &str, type_id: i64| {
        let mut content = rows[0].clone();

        content["id"] = json!(id);
        content["name"] = json!(name);
        content["slugId"] = Value::Null;
        content["translationGroupId"] = Value::Null;
        content["typeId"] = json!(type_id);
        content["path"] = json!(id.to_string());
        content["left"] = json!(format!("{id}.0000000000000000000000"));
        content["right"] = json!(format!("{}.0000000000000000000000", id + 1));

        content
    };

    insert_rows(
        database,
        "types",
        &[
            json!({"id": 910, "name": "not found", "handler": "not-found", "dateCreate": created}),
            json!({"id": 911, "name": "client error", "handler": "client-error", "dateCreate": created}),
            json!({"id": 912, "name": "failure", "handler": "failure", "dateCreate": created}),
            json!({"id": 913, "name": "tag only", "handler": "tag-only", "dateCreate": created}),
        ],
    )
    .await;
    insert_rows(
        database,
        "contents",
        &[
            error_content(50, "Introuvable", 910),
            error_content(52, "Erreur", 911),
            error_content(54, "Panne", 912),
        ],
    )
    .await;
    execute(
        database,
        &format!("UPDATE `{TABLE_PREFIX}contents` SET `typeId` = 913 WHERE `id` = 11"),
    )
    .await;
}

#[tokio::test]
async fn an_error_is_answered_by_the_error_page_of_its_status() {
    let site = MeasuredSite::write().await;
    let (_, application) = application(&site, options(true, true));
    let ask = async |url: &str| {
        application
            .clone()
            .oneshot(request(Method::GET, url))
            .await
            .expect("an answer")
    };

    // no element of the type of the handler: the status alone
    let bare = ask("https://www.site.test/missing").await;

    assert_eq!(bare.status(), StatusCode::NOT_FOUND);
    assert_eq!(body_of(bare).await, "");

    write_error_pages(&site).await;

    // an address nothing answers: the exact status wins over the range
    let not_found = ask("https://www.site.test/missing").await;

    assert_eq!(not_found.status(), StatusCode::NOT_FOUND);
    assert_eq!(headers_of(&not_found), json!([["Content-Type", "application/json"]]));
    assert_eq!(
        json_of(not_found).await,
        json!({ "error": "Introuvable", "status": 404, "message": "Not Found", "locale": null, "hasXeo": true })
    );

    // an error of a route of the application, in a range
    let forbidden = ask("https://www.site.test/api/forbidden").await;

    assert_eq!(forbidden.status(), StatusCode::FORBIDDEN);
    assert_eq!(
        json_of(forbidden).await,
        json!({ "error": "Erreur", "status": 403, "message": "not for you", "locale": null, "hasXeo": true })
    );

    // a request without its token
    let unprocessable = application
        .clone()
        .oneshot(request(Method::POST, "https://www.site.test/a-propos"))
        .await
        .expect("an answer");

    assert_eq!(unprocessable.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(json_of(unprocessable).await["error"], "Erreur");

    // the handler of a page fails: its markdown version is not announced, and the error page that fails itself
    // leaves the status alone
    let failed = ask("https://www.site.test/bare").await;

    assert_eq!(failed.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(headers_of(&failed), json!([]));
    assert_eq!(
        cookies_of(&failed),
        ["locale=fr; HttpOnly; SameSite=Lax; Secure; Path=/"]
    );
    assert_eq!(body_of(failed).await, "");

    // a status written by hand is left as it is
    let written_by_hand = ask("https://www.site.test/api/teapot").await;

    assert_eq!(written_by_hand.status(), StatusCode::IM_A_TEAPOT);
    assert_eq!(body_of(written_by_hand).await, "");
}

#[tokio::test]
async fn the_derived_files_are_served_under_the_url_of_their_folder() {
    let site = MeasuredSite::write().await;
    let folder = site.files.root.path().join("cache");
    let cache_folder = CmsCacheFolder {
        path: folder.to_str().expect("a path").to_owned(),
        url: "/cache".to_owned(),
    };
    let served = CmsOptions {
        cache_folder: Some(cache_folder),
        ..options(true, true)
    };
    let (_, application) = application(&site, served);
    let ask = async |method: Method, url: &str| {
        application
            .clone()
            .oneshot(request(method, url))
            .await
            .expect("an answer")
    };

    write_error_pages(&site).await;

    // the page whose image the PHP measured: the cache of files writes its derived file, under the name of the PHP
    let page = ask(Method::GET, "https://www.site.test/").await;

    assert_eq!(page.status(), StatusCode::OK);

    let written = std::fs::read(folder.join("seo/hero-c000ed.png")).expect("the derived file");
    let image = ask(Method::GET, "https://www.site.test/cache/seo/hero-c000ed.png").await;

    assert_eq!(image.status(), StatusCode::OK);
    assert_eq!(image.headers()[CONTENT_TYPE], "image/png");
    assert_eq!(cookies_of(&image), Vec::<String>::new());
    assert_eq!(
        to_bytes(image.into_body(), usize::MAX).await.expect("a body").to_vec(),
        written
    );

    // a file that is not there, and a folder: a 404 as any other, answered by the error page of the CMS
    for url in [
        "https://www.site.test/cache/seo/none.png",
        "https://www.site.test/cache/seo/",
        "https://www.site.test/cache/../fs/seo/hero.png",
    ] {
        let missing = ask(Method::GET, url).await;

        assert_eq!(missing.status(), StatusCode::NOT_FOUND, "{url}");
        assert_eq!(json_of(missing).await["error"], "Introuvable", "{url}");
    }

    // a request that changes something carries its token there as anywhere
    let posted = ask(Method::POST, "https://www.site.test/cache/seo/hero-c000ed.png").await;

    assert_eq!(posted.status(), StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn any_error_and_a_panic_are_answered_as_a_500() {
    let site = MeasuredSite::write().await;

    write_error_pages(&site).await;

    let handlers = CmsHandlers::new()
        .page("page", show_page)
        .page("tag-only", panicking)
        .error("failure", 500..=599, show_error);
    let (_, application) = application_of(&site, options(true, true), handlers);
    let ask = async |url: &str| {
        application
            .clone()
            .oneshot(request(Method::GET, url))
            .await
            .expect("an answer")
    };
    let broken = ask("https://www.site.test/api/broken").await;

    assert_eq!(broken.status(), StatusCode::INTERNAL_SERVER_ERROR);

    let broken = json_of(broken).await;

    assert_eq!(broken["error"], "Panne");
    assert_eq!(broken["status"], 500);
    assert!(broken["message"].as_str().expect("a message").contains("No such file"));

    // a route of the application that panics, then the handler of a page
    let panicked = ask("https://www.site.test/api/panic").await;

    assert_eq!(panicked.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(
        json_of(panicked).await,
        json!({ "error": "Panne", "status": 500, "message": "the route panicked", "locale": null, "hasXeo": true })
    );

    let panicked_page = ask("https://www.site.test/bare").await;

    assert_eq!(panicked_page.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(
        headers_of(&panicked_page),
        json!([["Content-Type", "application/json"]])
    );
    assert_eq!(json_of(panicked_page).await["message"], "the route panicked");
}

#[tokio::test]
async fn an_error_the_cms_has_no_page_for_is_answered_by_the_default_error_handler() {
    let site = MeasuredSite::write().await;
    let (_, application) = application_of(&site, options(true, true), handlers().default_error(show_default_error));
    let ask = async |url: &str| {
        application
            .clone()
            .oneshot(request(Method::GET, url))
            .await
            .expect("an answer")
    };

    // no element of the type of the handler
    let not_found = ask("https://www.site.test/missing").await;

    assert_eq!(not_found.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        json_of(not_found).await,
        json!({ "default": 404, "message": "Not Found", "locale": null })
    );

    write_error_pages(&site).await;

    // the page of the CMS when there is one, the default one when the page of the CMS fails
    assert_eq!(
        json_of(ask("https://www.site.test/missing").await).await["error"],
        "Introuvable"
    );

    let failed = ask("https://www.site.test/api/broken").await;

    assert_eq!(failed.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(json_of(failed).await["default"], 500);

    // a default handler that fails itself: the status alone
    let (_, failing) = application_of(
        &site,
        options(true, true),
        handlers().default_error(show_broken_default_error),
    );
    let alone = failing
        .clone()
        .oneshot(request(Method::GET, "https://www.site.test/api/broken"))
        .await
        .expect("an answer");

    assert_eq!(alone.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(body_of(alone).await, "");
}

/// A request of the measure, with the `Accept` header of a client that reads markdown.
fn markdown_request(url: &str) -> Request {
    let mut asked = request(Method::GET, url);

    asked
        .headers_mut()
        .insert(ACCEPT, "text/markdown, text/html;q=0.9".parse().expect("a header"));

    asked
}

#[tokio::test]
async fn a_page_answers_its_markdown_version_when_the_accept_header_asks_for_it() {
    let site = MeasuredSite::write().await;
    let (_, application) = application(&site, options(true, true));
    let measured = &site.measured["process"]["full"];

    for (page, document) in [("aboutEn", "mdAboutEn"), ("about", "mdAbout"), ("news", "mdNews")] {
        let url = measured[page]["url"].as_str().expect("a URL");
        let response = application
            .clone()
            .oneshot(markdown_request(url))
            .await
            .expect("an answer");

        assert_eq!(response.status(), StatusCode::OK, "{page}");
        assert_eq!(
            headers_of(&response),
            json!([["Content-Type", "text/markdown; charset=utf-8"], ["Vary", "Accept"]]),
            "{page}"
        );
        assert_eq!(body_of(response).await, measured[document]["body"], "{page}");
    }

    let mut html_first = request(Method::GET, "http://www.site.test/about");

    html_first
        .headers_mut()
        .insert(ACCEPT, "text/html, text/markdown;q=0.9".parse().expect("a header"));

    let response = application.clone().oneshot(html_first).await.expect("an answer");

    assert_eq!(
        headers_of(&response),
        json!([
            ["Content-Type", "application/json"],
            [
                "Link",
                "<http://www.site.test/about.md>; rel=\"alternate\"; type=\"text/markdown\""
            ],
            ["Vary", "Accept"]
        ])
    );
    assert_eq!(json_of(response).await["element"], json!(["Content", "About"]));
}

#[tokio::test]
async fn a_redirection_of_a_handler_is_answered_whatever_the_accept_header() {
    let site = MeasuredSite::write().await;
    let database = site.dcore.database();
    let measured = &site.measured["process"]["full"];

    insert_rows(
        database,
        "types",
        &[json!({"id": 902, "name": "Redirected", "handler": "redirected", "dateCreate": "2026-01-01 00:00:00"})],
    )
    .await;
    execute(
        database,
        &format!("UPDATE `{TABLE_PREFIX}contents` SET `typeId` = 902 WHERE `id` = 11"),
    )
    .await;

    let (_, application) = application_of(&site, options(true, true), handlers().page("redirected", redirect_page));

    for asks_markdown in [false, true] {
        let asked = |url: &str| match asks_markdown {
            true => markdown_request(url),
            false => request(Method::GET, url),
        };
        let redirected = application
            .clone()
            .oneshot(asked("https://www.site.test/bare"))
            .await
            .expect("an answer");

        assert_eq!(redirected.status(), StatusCode::FOUND);
        assert_eq!(
            headers_of(&redirected),
            json!([
                ["Location", "/about"],
                [
                    "Link",
                    "<https://www.site.test/bare.md>; rel=\"alternate\"; type=\"text/markdown\""
                ]
            ])
        );

        for name in ["redirect", "robots", "mdAboutEn", "missing", "excluded"] {
            let expected = &measured[name];
            let response = application
                .clone()
                .oneshot(asked(expected["url"].as_str().expect("a URL")))
                .await
                .expect("an answer");

            assert_eq!(response.status().as_u16(), expected["status"], "{name}");
            assert_eq!(headers_of(&response), expected["headers"], "{name}");
        }
    }
}

#[tokio::test]
async fn a_type_is_written_for_each_route_no_type_carries() {
    let site = MeasuredSite::write().await;
    let database = site.dcore.database();

    insert_rows(
        database,
        "types",
        &[json!({"id": 920, "name": "client error", "handler": "something-else", "dateCreate": "2026-01-01 00:00:00"})],
    )
    .await;

    let (cms, _) = application(&site, options(false, false));
    let types = async || {
        let rows = site
            .dcore
            .scope(None)
            .models()
            .query::<r#type::Entity>()
            .order_by(r#type::Column::Id, sea_orm::Order::Asc)
            .all()
            .await
            .expect("the types");

        rows.into_iter()
            .map(|row| {
                json!([
                    row.id <= 920,
                    row.name,
                    row.handler,
                    row.content_allowed,
                    row.tag_allowed
                ])
            })
            .collect::<Vec<_>>()
    };

    cms.register_types().await.expect("the types written");

    let written = types().await;

    assert_eq!(
        written,
        [
            json!([true, "Page", "page", true, true]),
            json!([true, "client error", "something-else", true, true]),
            json!([false, "form", "form", true, false]),
            json!([false, "tag only", "tag-only", false, true]),
            json!([false, "not found", "not-found", true, true]),
            json!([false, "failure", "failure", true, true]),
        ]
    );

    cms.register_types().await.expect("nothing more");
    assert_eq!(types().await, written);
    assert_eq!(
        site.dcore
            .scope(None)
            .models()
            .query::<r#type::Entity>()
            .filter(r#type::Column::Handler.eq("client-error"))
            .count()
            .await
            .expect("a count"),
        0
    );
}

#[test]
fn the_name_of_a_type_is_its_route_in_words() {
    let measured = [
        ("not-found", "not found"),
        ("serverError", "server error"),
        ("error-404", "error 404"),
        ("blog.post", "blog post"),
        ("page_list", "page list"),
        ("HTMLPage", "html page"),
    ];

    for (route, name) in measured {
        assert_eq!(type_name(route), name);
    }
}
