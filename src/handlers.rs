use axum::handler::Handler;
use axum::routing::{MethodRouter, any};
use blackcube_ssr::{ErrorStatuses, Handlers};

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
/// An error handler is a handler given the statuses it answers.
pub struct CmsHandlers<S = ()> {
    handlers: Vec<CmsHandler<S>>,
}

impl<S: Clone + Send + Sync + 'static> CmsHandlers<S> {
    pub fn new() -> CmsHandlers<S> {
        CmsHandlers { handlers: Vec::new() }
    }

    /// The handler of a route whose pages are contents or tags.
    pub fn page<H, T>(self, route: impl Into<String>, handler: H) -> CmsHandlers<S>
    where
        H: Handler<T, S>,
        T: 'static,
    {
        self.with(route.into(), CmsElements::ContentsAndTags, None, any(handler))
    }

    /// The handler of a route whose pages are contents: the type written for the route allows no tag.
    pub fn content_page<H, T>(self, route: impl Into<String>, handler: H) -> CmsHandlers<S>
    where
        H: Handler<T, S>,
        T: 'static,
    {
        self.with(route.into(), CmsElements::Contents, None, any(handler))
    }

    /// The handler of a route whose pages are tags: the type written for the route allows no content.
    pub fn tag_page<H, T>(self, route: impl Into<String>, handler: H) -> CmsHandlers<S>
    where
        H: Handler<T, S>,
        T: 'static,
    {
        self.with(route.into(), CmsElements::Tags, None, any(handler))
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
            any(handler),
        )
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
    /// The registry the routing reads, and what each route serves.
    pub(crate) fn into_registry(self) -> (Handlers<MethodRouter>, Vec<(String, CmsElements)>) {
        let mut registry = Handlers::new();
        let mut served = Vec::with_capacity(self.handlers.len());

        for handler in self.handlers {
            served.push((handler.route.clone(), handler.elements));
            registry = match handler.statuses {
                Some(statuses) => registry.with_error(handler.route, statuses, handler.handler),
                None => registry.with_page(handler.route, handler.handler),
            };
        }

        (registry, served)
    }
}
