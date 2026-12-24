use std::sync::Mutex;

use axum::http::HeaderMap;
use base64::Engine;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE_NO_PAD};
use subtle::ConstantTimeEq;

use crate::cookies::cookie_value;

/// The names the token travels under: the cookie that keeps it, the field of a form and the header that send it back
/// — the ones of a PHP Blackcube application.
pub const CSRF_COOKIE_NAME: &str = "csrf";
pub const CSRF_PARAMETER_NAME: &str = "_csrf";
pub const CSRF_HEADER_NAME: &str = "X-CSRF-Token";

/// A token is 24 random bytes in URL-safe base64: 32 characters.
const TOKEN_BYTES: usize = 24;
const TOKEN_LENGTH: usize = 32;

/// The CSRF token of one request: the one the visitor keeps, or the one it is given.
#[derive(Debug)]
pub(crate) struct CsrfState {
    kept: Option<String>,
    issued: Mutex<Option<String>>,
}

impl CsrfState {
    /// Reads the token the visitor keeps. A cookie that is not a token is no token.
    pub fn of(headers: &HeaderMap) -> CsrfState {
        CsrfState {
            kept: cookie_value(headers, CSRF_COOKIE_NAME).filter(|kept| is_token(kept)),
            issued: Mutex::default(),
        }
    }

    /// The token under a random mask, in URL-safe base64: another value at each call. A visitor without a token is
    /// given one, once for the request.
    pub fn masked_token(&self) -> String {
        let token = self.token();
        let mut mask = vec![0u8; token.len()];

        rand::fill(&mut mask[..]);

        let masked: Vec<u8> = mask
            .iter()
            .zip(token.as_bytes())
            .map(|(mask, token)| mask ^ token)
            .collect();

        STANDARD
            .encode([mask, masked].concat())
            .replace('+', "-")
            .replace('/', "_")
    }

    /// `true` when what the request sent, unmasked, is the token the visitor keeps. Compared in constant time.
    pub fn is_valid(&self, sent: Option<&str>) -> bool {
        match (&self.kept, sent) {
            (Some(kept), Some(sent)) => bool::from(unmask(sent).ct_eq(kept.as_bytes())),
            _ => false,
        }
    }

    /// The token this request gave to a visitor that had none: the cookie to write.
    pub fn issued(&self) -> Option<String> {
        self.issued.lock().expect("the token of the request").clone()
    }

    fn token(&self) -> String {
        match &self.kept {
            Some(kept) => kept.clone(),
            None => self
                .issued
                .lock()
                .expect("the token of the request")
                .get_or_insert_with(random_token)
                .clone(),
        }
    }
}

/// What the request sent as its token: the `_csrf` field of its body, else the `X-CSRF-Token` header. An empty value
/// and `0` are no value.
pub(crate) fn sent_token(field: Option<String>, headers: &HeaderMap) -> Option<String> {
    let header = headers
        .get(CSRF_HEADER_NAME)
        .and_then(|header| header.to_str().ok())
        .map(str::to_owned);

    field
        .filter(|field| is_given(field))
        .or(header.filter(|header| is_given(header)))
}

fn is_given(value: &str) -> bool {
    value.is_empty() == false && value != "0"
}

fn is_token(value: &str) -> bool {
    value.len() == TOKEN_LENGTH
        && value
            .bytes()
            .all(|character| character.is_ascii_alphanumeric() || character == b'_' || character == b'-')
}

fn random_token() -> String {
    let mut bytes = [0u8; TOKEN_BYTES];

    rand::fill(&mut bytes[..]);

    URL_SAFE_NO_PAD.encode(bytes)
}

/// The token a masked value carries: its second half under its first one. Empty for a value that is not one.
fn unmask(masked: &str) -> Vec<u8> {
    let standard = masked.replace('-', "+").replace('_', "/");
    let decoded = STANDARD
        .decode(&standard)
        .or_else(|_| STANDARD_NO_PAD.decode(standard.trim_end_matches('=')))
        .unwrap_or_default();
    let (mask, masked_token) = decoded.split_at(decoded.len() / 2);

    match mask.len() == masked_token.len() {
        true => mask
            .iter()
            .zip(masked_token)
            .map(|(mask, token)| mask ^ token)
            .collect(),
        false => Vec::new(),
    }
}
