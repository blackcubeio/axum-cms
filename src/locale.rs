use axum::http::HeaderMap;
use blackcube_dcore::{DcoreError, DcoreScope};
use blackcube_ssr::supported_language_ids;

use crate::cookies::cookie_value;

/// The cookie the language of the visitor is kept in — the one of a PHP Blackcube application.
pub const LOCALE_COOKIE_NAME: &str = "locale";

/// `true` when the site handles the language: one of its active languages.
pub(crate) async fn is_supported(scope: &DcoreScope, language_id: &str) -> Result<bool, DcoreError> {
    Ok(supported_language_ids(scope)
        .await?
        .iter()
        .any(|supported| supported == language_id))
}

/// The language a request asks for: the one its cookie keeps when the site handles it; else the one the application
/// gave; `None` when there is none.
pub(crate) async fn requested_locale(
    scope: &DcoreScope,
    headers: &HeaderMap,
    given: Option<String>,
) -> Result<Option<String>, DcoreError> {
    let kept = cookie_value(headers, LOCALE_COOKIE_NAME);

    match kept {
        Some(kept) if is_supported(scope, &kept).await? == true => Ok(Some(kept)),
        _ => Ok(given),
    }
}
