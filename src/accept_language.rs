//! `Accept-Language` read by ICU, the library PHP reads it with (`rust_icu`, its bindings): the same header gives
//! the same language in both, for the same version of ICU.

use std::ffi::{CStr, CString, c_char};

use rust_icu_common::Error;
use rust_icu_sys::{UAcceptResult, UErrorCode, versioned_function};
use rust_icu_uloc::{ULoc, get_default};

/// The longest locale PHP takes back from ICU (`INTL_MAX_LOCALE_LEN`), and the longest tag of a header it gives to
/// ICU (`ULOC_FULLNAME_CAPACITY`), in bytes.
const LOCALE_MAX_LENGTH: usize = 156;
const HEADER_TAG_MAX_LENGTH: usize = 157;

/// The language an `Accept-Language` header asks for, as the PHP reads it
/// (`Blackcube\Ssr\YiiLocaleManager::applyLocale()`):
///
/// ```php
/// $accept === '' ? '' : (string) Locale::getPrimaryLanguage(Locale::acceptFromHttp($accept) ?: '')
/// ```
///
/// An empty header asks for none. When the header matches no locale, the language is the one of the locale by default
/// of ICU — what `Locale::getPrimaryLanguage('')` gives.
pub(crate) fn primary_language(header: &[u8]) -> String {
    match header.is_empty() {
        true => String::new(),
        false => accepted_locale(header)
            .unwrap_or_else(get_default)
            .language()
            .unwrap_or_default(),
    }
}

/// `Locale::acceptFromHttp()` of PHP: the locale ICU has data for that fits the header the best
/// (`uloc_acceptLanguageFromHTTP()` on the locales of `ures_openAvailableLocales()`); `None` when none fits.
fn accepted_locale(header: &[u8]) -> Option<ULoc> {
    let read = header.split(|byte| *byte == 0).next().unwrap_or_default();
    let given = CString::new(read).ok().filter(|_| is_header_read(header));

    given.and_then(|given| {
        let mut status = UErrorCode::U_ZERO_ERROR;
        let mut outcome = UAcceptResult::ULOC_ACCEPT_FAILED;
        let mut locale: [c_char; LOCALE_MAX_LENGTH + 1] = [0; LOCALE_MAX_LENGTH + 1];
        // SAFETY: `locale` holds `LOCALE_MAX_LENGTH` bytes and a final NUL ICU never writes over, `given` is a C
        // string, and the enumeration ICU opens is closed before it is left.
        let length = unsafe {
            let available = versioned_function!(ures_openAvailableLocales)(std::ptr::null(), &mut status);
            let length = versioned_function!(uloc_acceptLanguageFromHTTP)(
                locale.as_mut_ptr(),
                LOCALE_MAX_LENGTH as i32,
                &mut outcome,
                given.as_ptr(),
                available,
                &mut status,
            );

            versioned_function!(uenum_close)(available);

            length
        };
        let is_accepted =
            Error::ok_or_warning(status).is_ok() && length >= 0 && outcome != UAcceptResult::ULOC_ACCEPT_FAILED;

        match is_accepted {
            // SAFETY: `locale` ends with a NUL, see above.
            true => ULoc::try_from(unsafe { CStr::from_ptr(locale.as_ptr()) }).ok(),
            false => None,
        }
    })
}

/// Whether PHP gives a header to ICU: one longer than a tag may be must have each of its tags short enough.
fn is_header_read(header: &[u8]) -> bool {
    header.len() <= HEADER_TAG_MAX_LENGTH
        || header
            .split(|byte| *byte == b',')
            .all(|tag| tag.len() <= HEADER_TAG_MAX_LENGTH)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use rust_icu_uloc::{ULoc, set_default};
    use serde_json::Value;

    use super::primary_language;

    /// `php-accept-language.json`: for 178 headers, the locale `Locale::acceptFromHttp()` gave and the language
    /// `Locale::getPrimaryLanguage()` gave of it, on a machine whose locale is `default`. Copied from
    /// `@blackcube/nestjs-cms`, never edited to make a test pass.
    #[test]
    fn reads_a_header_as_the_php_does() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/php-accept-language.json");
        let measured: Value = serde_json::from_slice(&std::fs::read(path).expect("the measure")).expect("a JSON");
        let default_locale = ULoc::try_from(measured["default"].as_str().expect("a locale")).expect("a locale");
        let values = measured["values"].as_array().expect("the headers");

        set_default(&default_locale).expect("the locale by default");
        for value in values {
            let header = value[0].as_str().expect("a header");

            assert_eq!(
                primary_language(header.as_bytes()),
                value[2].as_str().expect("a language"),
                "{header:?}"
            );
        }
        assert_eq!(values.len(), 178);
        assert_eq!(primary_language(b"la"), "it");
        assert_eq!(primary_language(b"ht"), "fr");
        assert_eq!(primary_language(b"sh"), "bs");
    }
}
