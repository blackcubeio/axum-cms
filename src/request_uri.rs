use axum::extract::{OriginalUri, Request};
use axum::http::HeaderMap;
use axum::http::header::HOST;
use blackcube_ssr::RequestUri;

/// The address the visitor wrote: behind a proxy, the scheme and the host are the forwarded ones
/// (`X-Forwarded-Proto`, `X-Forwarded-Host`). The host is given without its port, the path without its query, as the
/// request wrote it.
pub(crate) fn request_uri(request: &Request) -> RequestUri {
    let headers = request.headers();
    let uri = request
        .extensions()
        .get::<OriginalUri>()
        .map_or(request.uri(), |original| &original.0);
    let scheme = first_value(headers, "x-forwarded-proto")
        .or(uri.scheme_str().map(str::to_owned))
        .unwrap_or("http".to_owned());
    let host = first_value(headers, "x-forwarded-host")
        .or(first_value(headers, HOST.as_str()))
        .or(uri.host().map(str::to_owned))
        .unwrap_or_default();

    RequestUri::new(scheme.to_ascii_lowercase(), hostname_of(&host), uri.path())
}

/// The first value of a header a proxy may have written several times in (`https, http`).
fn first_value(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get(name)
        .and_then(|header| header.to_str().ok())
        .and_then(|header| header.split(',').next())
        .map(|value| value.trim().to_owned())
        .filter(|value| value.is_empty() == false)
}

/// A host without its port: `www.site.test:8080` is `www.site.test`, `[::1]:3000` is `[::1]`.
fn hostname_of(host: &str) -> &str {
    let bracketed = host
        .strip_prefix('[')
        .and_then(|rest| rest.find(']'))
        .map(|end| &host[..end + 2]);
    let unported = host
        .rsplit_once(':')
        .filter(|(_, port)| port.bytes().all(|character| character.is_ascii_digit()))
        .map(|(hostname, _)| hostname);

    bracketed.or(unported).unwrap_or(host)
}
