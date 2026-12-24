use std::convert::Infallible;
use std::sync::Arc;

use axum::extract::FromRequestParts;
use axum::http::StatusCode;
use axum::http::request::Parts;
use axum::response::{IntoResponseParts, ResponseParts};
use blackcube_dcore::models::{content, slug, tag};
use blackcube_dcore::{DcoreScope, Element};
use blackcube_ssr::{RequestUri, XeoInjection};

use crate::csrf::CsrfState;
use crate::exception::CmsException;

/// What the CMS knows of a request, kept in its extensions: the parameters below read it.
#[derive(Clone)]
pub(crate) struct CmsContext {
    pub scope: DcoreScope,
    pub uri: RequestUri,
    pub locale: Option<String>,
    pub element: Option<Element>,
    pub xeo: Option<XeoInjection>,
    pub exception: Option<CmsException>,
    pub csrf: Arc<CsrfState>,
}

impl CmsContext {
    pub fn of(parts: &Parts) -> Result<&CmsContext, CmsException> {
        parts.extensions.get::<CmsContext>().ok_or_else(|| {
            CmsException::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                "The CMS is not mounted on this route",
            )
        })
    }

    fn expected(&self, expected: &str) -> CmsException {
        let given = match &self.element {
            Some(Element::Content(_)) => "element is Content",
            Some(Element::Tag(_)) => "element is Tag",
            None => "the request is not a page of the CMS",
        };

        CmsException::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Handler expects {expected} but {given}"),
        )
    }
}

/// The CMS as this request sees it: what a handler reads the site with. Given to every route the CMS is mounted on,
/// the ones of the application included.
#[derive(Clone)]
pub struct CmsScope(pub DcoreScope);

/// The address of the request as the visitor wrote it: its scheme and its host behind a proxy, its path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CmsUri(pub RequestUri);

/// The language of the request: the one of the page when the site handles it, else the one the visitor kept, else
/// the default one of the application. `None` when none is set.
///
/// Given by the application in the extensions of a request before the CMS, it is the language of a request that asks
/// for none. Returned with a response — `(CmsLocale(Some(language)), Redirect::to("/"))` —, it is a language switch:
/// the language is kept in the cookie of the visitor when the site handles it, and ignored otherwise.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CmsLocale(pub Option<String>);

impl IntoResponseParts for CmsLocale {
    type Error = Infallible;

    fn into_response_parts(self, mut parts: ResponseParts) -> Result<ResponseParts, Infallible> {
        parts.extensions_mut().insert(self);

        Ok(parts)
    }
}

/// The page of the request: a content or a tag. On a route that is not a page of the CMS, the request fails (500).
#[derive(Debug, Clone, PartialEq)]
pub struct CmsElement(pub Element);

/// The page of the request, a content. On a page that is a tag the request fails (500):
/// `Handler expects Content but element is Tag`.
#[derive(Debug, Clone, PartialEq)]
pub struct CmsContent(pub content::Model);

/// The page of the request, a tag. On a page that is a content the request fails (500):
/// `Handler expects Tag but element is Content`.
#[derive(Debug, Clone, PartialEq)]
pub struct CmsTag(pub tag::Model);

/// The slug of the page, `None` when it has none.
#[derive(Debug, Clone, PartialEq)]
pub struct CmsSlug(pub Option<slug::Model>);

/// The SEO data of the page — its metadata, its structured data, the link of its markdown version —, ready to write
/// the tags of the head (`head_tags()`). `None` when the application did not ask for them (`xeo`), or when the page
/// has no slug.
#[derive(Debug, Clone, PartialEq)]
pub struct CmsXeo(pub Option<XeoInjection>);

/// The CSRF token of the visitor under a random mask: the value to write in the page, another one at each request.
/// The first one given to a visitor writes the cookie of the token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CsrfToken(pub String);

impl<S: Send + Sync> FromRequestParts<S> for CmsScope {
    type Rejection = CmsException;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<CmsScope, CmsException> {
        CmsContext::of(parts).map(|context| CmsScope(context.scope.clone()))
    }
}

impl<S: Send + Sync> FromRequestParts<S> for CmsUri {
    type Rejection = CmsException;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<CmsUri, CmsException> {
        CmsContext::of(parts).map(|context| CmsUri(context.uri.clone()))
    }
}

impl<S: Send + Sync> FromRequestParts<S> for CmsLocale {
    type Rejection = CmsException;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<CmsLocale, CmsException> {
        CmsContext::of(parts).map(|context| CmsLocale(context.locale.clone()))
    }
}

impl<S: Send + Sync> FromRequestParts<S> for CmsElement {
    type Rejection = CmsException;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<CmsElement, CmsException> {
        let context = CmsContext::of(parts)?;

        match &context.element {
            Some(element) => Ok(CmsElement(element.clone())),
            None => Err(context.expected("Content|Tag")),
        }
    }
}

impl<S: Send + Sync> FromRequestParts<S> for CmsContent {
    type Rejection = CmsException;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<CmsContent, CmsException> {
        let context = CmsContext::of(parts)?;

        match &context.element {
            Some(Element::Content(content)) => Ok(CmsContent(content.clone())),
            _ => Err(context.expected("Content")),
        }
    }
}

impl<S: Send + Sync> FromRequestParts<S> for CmsTag {
    type Rejection = CmsException;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<CmsTag, CmsException> {
        let context = CmsContext::of(parts)?;

        match &context.element {
            Some(Element::Tag(tag)) => Ok(CmsTag(tag.clone())),
            _ => Err(context.expected("Tag")),
        }
    }
}

impl<S: Send + Sync> FromRequestParts<S> for CmsSlug {
    type Rejection = CmsException;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<CmsSlug, CmsException> {
        let context = CmsContext::of(parts)?;

        match &context.element {
            Some(element) => Ok(CmsSlug(element.slug(&context.scope.entities()).one().await?)),
            None => Ok(CmsSlug(None)),
        }
    }
}

impl<S: Send + Sync> FromRequestParts<S> for CmsXeo {
    type Rejection = CmsException;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<CmsXeo, CmsException> {
        CmsContext::of(parts).map(|context| CmsXeo(context.xeo.clone()))
    }
}

impl<S: Send + Sync> FromRequestParts<S> for CsrfToken {
    type Rejection = CmsException;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<CsrfToken, CmsException> {
        CmsContext::of(parts).map(|context| CsrfToken(context.csrf.masked_token()))
    }
}
