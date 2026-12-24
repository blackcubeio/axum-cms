use axum::http::header::COOKIE;
use axum::http::{HeaderMap, HeaderValue};
use cookie::{Cookie, SameSite};

/// The value of a cookie of the request, `None` when the visitor does not send it.
pub(crate) fn cookie_value(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|header| header.to_str().ok())
        .flat_map(|header| Cookie::split_parse(header.to_owned()))
        .filter_map(Result::ok)
        .find(|cookie| cookie.name() == name)
        .map(|cookie| cookie.value().to_owned())
}

/// A cookie kept for the visit: `HttpOnly`, the whole site, `SameSite=Lax`, `Secure` on https, no lifetime. `None` for
/// a value a header cannot carry.
pub(crate) fn visit_cookie(name: &str, value: &str, is_secure: bool) -> Option<HeaderValue> {
    let cookie = Cookie::build((name, value))
        .http_only(true)
        .path("/")
        .same_site(SameSite::Lax)
        .secure(is_secure)
        .build();

    HeaderValue::from_str(&cookie.to_string()).ok()
}
