use axum::handler::Handler;
use axum::response::{IntoResponse, Response};
use axum::routing::{MethodRouter, any};
use blackcube_ssr::{ErrorStatuses, Handlers};
use tower_http::catch_panic::CatchPanicLayer;

use crate::exception::CmsException;

/// What a handler serves: it decides what the type written for its route allows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CmsElements {
    ContentsAndTags,
    Contents,
    Tags,
}

struct CmsHandler<S> {
    route: String,
    elements: CmsElements,
    statuses: Option<ErrorStatuses>,
    handler: MethodRouter<S>,
}

/// THE HANDLERS OF THE APPLICATION, by route. A route is the `handler` column of the types it serves: an element is
/// answered by the handler whose route its type names. It is not a URL.
///
/// A handler is an axum handler: a function that takes extractors and returns a response. It takes the page through
/// the parameters of the CMS — `CmsContent`, `CmsTag`, `CmsElement`, `CmsSlug`, `CmsXeo`, `CmsScope`, `CmsLocale`,
/// `CsrfToken`, `CmsException` — mixed with the ones of axum, in any order. The same handler answers every method: a
/// page of the CMS is asked by its URL, `Method` tells a `GET` from the `POST` of a form.
///
/// An error handler is a handler given the statuses it answers: it builds the page of an element of its type, as any
/// page. The error handler by default has no element: it answers the errors the CMS has no page for.
pub struct CmsHandlers<S = ()> {
    handlers: Vec<CmsHandler<S>>,
    default_error: Option<MethodRouter<S>>,
}

/// What `CmsHandlers` gives `Cms`.
pub(crate) struct CmsRegistry {
    pub handlers: Handlers<MethodRouter>,
    pub served: Vec<(String, CmsElements)>,
    pub default_error: Option<MethodRouter>,
}

/// A handler that panics answers a 500, which the error page answers as any other error.
pub(crate) fn panic_response(panic: Box<dyn std::any::Any + Send + 'static>) -> Response {
    let exception = CmsException::of_panic(panic);

    tracing::error!("A handler panicked: {exception}");

    exception.into_response()
}

fn guarded<S, H, T>(handler: H) -> MethodRouter<S>
where
    S: Clone + Send + Sync + 'static,
    H: Handler<T, S>,
    T: 'static,
{
    any(handler).layer(CatchPanicLayer::custom(panic_response))
}

impl<S: Clone + Send + Sync + 'static> CmsHandlers<S> {
    pub fn new() -> CmsHandlers<S> {
        CmsHandlers {
            handlers: Vec::new(),
            default_error: None,
        }
    }

    /// The handler of a route whose pages are contents or tags.
    pub fn page<H, T>(self, route: impl Into<String>, handler: H) -> CmsHandlers<S>
    where
        H: Handler<T, S>,
        T: 'static,
    {
        self.with(route.into(), CmsElements::ContentsAndTags, None, guarded(handler))
    }

    /// The handler of a route whose pages are contents: the type written for the route allows no tag.
    pub fn content_page<H, T>(self, route: impl Into<String>, handler: H) -> CmsHandlers<S>
    where
        H: Handler<T, S>,
        T: 'static,
    {
        self.with(route.into(), CmsElements::Contents, None, guarded(handler))
    }

    /// The handler of a route whose pages are tags: the type written for the route allows no content.
    pub fn tag_page<H, T>(self, route: impl Into<String>, handler: H) -> CmsHandlers<S>
    where
        H: Handler<T, S>,
        T: 'static,
    {
        self.with(route.into(), CmsElements::Tags, None, guarded(handler))
    }

    /// The handler of the page of an error: `404`, or `500..=599`. The exact status wins over a range.
    pub fn error<H, T>(self, route: impl Into<String>, statuses: impl Into<ErrorStatuses>, handler: H) -> CmsHandlers<S>
    where
        H: Handler<T, S>,
        T: 'static,
    {
        self.with(
            route.into(),
            CmsElements::ContentsAndTags,
            Some(statuses.into()),
            guarded(handler),
        )
    }

    /// The error handler by default of the application: it answers an error the CMS has no page for — no handler
    /// for its status, no element of its type, or a page that failed. It is given the error (`CmsException`), not an
    /// element. Without it, such an error is answered by its status alone.
    pub fn default_error<H, T>(mut self, handler: H) -> CmsHandlers<S>
    where
        H: Handler<T, S>,
        T: 'static,
    {
        self.default_error = Some(guarded(handler));

        self
    }

    /// Gives the handlers the state of the application: what `Cms::new()` takes.
    pub fn with_state(self, state: S) -> CmsHandlers<()> {
        CmsHandlers {
            handlers: self
                .handlers
                .into_iter()
                .map(|handler| CmsHandler {
                    route: handler.route,
                    elements: handler.elements,
                    statuses: handler.statuses,
                    handler: handler.handler.with_state(state.clone()),
                })
                .collect(),
            default_error: self.default_error.map(|handler| handler.with_state(state)),
        }
    }

    /// A route already there takes the new handler, at its place.
    fn with(
        mut self,
        route: String,
        elements: CmsElements,
        statuses: Option<ErrorStatuses>,
        handler: MethodRouter<S>,
    ) -> CmsHandlers<S> {
        let added = CmsHandler {
            route,
            elements,
            statuses,
            handler,
        };

        match self.handlers.iter_mut().find(|known| known.route == added.route) {
            Some(known) => *known = added,
            None => self.handlers.push(added),
        }

        self
    }
}

impl<S: Clone + Send + Sync + 'static> Default for CmsHandlers<S> {
    fn default() -> CmsHandlers<S> {
        CmsHandlers::new()
    }
}

impl CmsHandlers<()> {
    /// The registry the routing reads, what each route serves, and the error handler by default.
    pub(crate) fn into_registry(self) -> CmsRegistry {
        let mut handlers = Handlers::new();
        let mut served = Vec::with_capacity(self.handlers.len());

        for handler in self.handlers {
            served.push((handler.route.clone(), handler.elements));
            handlers = match handler.statuses {
                Some(statuses) => handlers.with_error(handler.route, statuses, handler.handler),
                None => handlers.with_page(handler.route, handler.handler),
            };
        }

        CmsRegistry {
            handlers,
            served,
            default_error: self.default_error,
        }
    }
}
