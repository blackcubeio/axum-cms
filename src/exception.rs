use std::any::Any;
use std::convert::Infallible;
use std::fmt;

use axum::extract::{FromRequestParts, OptionalFromRequestParts};
use axum::http::StatusCode;
use axum::http::request::Parts;
use axum::response::{IntoResponse, Response};

use crate::context::CmsContext;

/// WHAT A ROUTE ANSWERS WHEN IT CANNOT ANSWER: a status and what happened. It is what a handler of the application
/// returns as its error, and what the CMS answers by itself for an address nothing answers (404), a request without
/// its CSRF token (422), a database that refuses (500).
///
/// Any error becomes one with `?`: it is a 500 whose message is the one of the error. A handler that panics is a 500
/// too.
///
/// A response that carries one is answered as the PHP answers an exception: by the error page of the CMS for its
/// status, when the application has a handler for it and the site an element of its type; else by the error handler
/// by default of the application (`CmsHandlers::default_error()`), when it gave one; else by the status alone,
/// without a body. A response written by hand with an error status is left as it is.
///
/// As a parameter of an error handler, it is the error whose page is being built.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CmsException {
    status: StatusCode,
    message: String,
}

impl CmsException {
    pub fn new(status: StatusCode, message: impl Into<String>) -> CmsException {
        CmsException {
            status,
            message: message.into(),
        }
    }

    /// The status alone: the message is its reason (`Not Found`).
    pub fn of(status: StatusCode) -> CmsException {
        CmsException::new(status, status.canonical_reason().unwrap_or_default())
    }

    /// What a handler that panicked answers: a 500 whose message is the one of the panic.
    pub(crate) fn of_panic(panic: Box<dyn Any + Send + 'static>) -> CmsException {
        let message = match (panic.downcast_ref::<String>(), panic.downcast_ref::<&str>()) {
            (Some(message), _) => message.clone(),
            (None, Some(message)) => (*message).to_owned(),
            (None, None) => "The handler panicked".to_owned(),
        };

        CmsException::new(StatusCode::INTERNAL_SERVER_ERROR, message)
    }

    pub fn is_server_error(&self) -> bool {
        self.status.is_server_error()
    }

    pub fn status(&self) -> StatusCode {
        self.status
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for CmsException {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

/// Any error is a 500, as an exception nothing caught is in PHP: `?` is enough in a handler that answers
/// `Result<_, CmsException>`. `CmsException` is not itself a `std::error::Error`, so that this holds for all of them.
impl<E: std::error::Error + Send + Sync + 'static> From<E> for CmsException {
    fn from(error: E) -> CmsException {
        CmsException::new(StatusCode::INTERNAL_SERVER_ERROR, error.to_string())
    }
}

impl IntoResponse for CmsException {
    fn into_response(self) -> Response {
        let mut response = self.status.into_response();

        response.extensions_mut().insert(self);

        response
    }
}

/// In an error handler, the error whose page is being built. In any other handler it is a 500: an error handler
/// alone is given one.
impl<S: Send + Sync> FromRequestParts<S> for CmsException {
    type Rejection = CmsException;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<CmsException, CmsException> {
        CmsContext::of(parts)?.exception.clone().ok_or_else(|| {
            CmsException::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Handler expects CmsException but the request is not answered by an error page",
            )
        })
    }
}

/// `Option<CmsException>`: `None` in a handler that is not answering an error.
impl<S: Send + Sync> OptionalFromRequestParts<S> for CmsException {
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Option<CmsException>, Infallible> {
        Ok(parts
            .extensions
            .get::<CmsContext>()
            .and_then(|context| context.exception.clone()))
    }
}
