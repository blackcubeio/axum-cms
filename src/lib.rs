//! The Blackcube CMS for axum: one mount that routes a request to the handler of its page, answers the special
//! routes and the redirects, keeps the language of the visitor, answers an error with the error pages of the CMS,
//! and writes and checks the CSRF token.

mod accept_language;
mod cms;
mod context;
mod cookies;
mod csrf;
mod exception;
mod handlers;
mod locale;
mod options;
mod request_uri;
mod settings;
mod types;

pub use cms::{Cms, cms_routing};
pub use context::{CmsContent, CmsElement, CmsLocale, CmsScope, CmsSlug, CmsTag, CmsUri, CmsXeo, CsrfToken};
pub use csrf::{CSRF_COOKIE_NAME, CSRF_HEADER_NAME, CSRF_PARAMETER_NAME};
pub use exception::CmsException;
pub use handlers::{CmsElements, CmsHandlers};
pub use locale::LOCALE_COOKIE_NAME;
pub use options::{CmsOptions, JsonLdTransformer};
pub use settings::{CmsSettings, CmsSettingsError};
pub use types::type_name;
