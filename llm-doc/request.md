# axum-cms — One request

## Order (`Cms::respond()`, `Cms::answer()`, `src/cms.rs`)

1. The scope of dcore is opened, the address is read (`src/request_uri.rs`), the token of the cookie `csrf` is read.
2. CSRF: a request that changes something must carry the token (below). Refused: `CmsException` 422.
3. Language: with `locale`, the language the request asks for (below).
4. `SsrRouting::find(&scope, &handlers, &uri)` of `blackcube-ssr` (its `llm-doc`, `routing.md`): excluded prefix → nothing; special route; slug of the host → redirect or element.
5. Nothing found → the request goes on to the routes of the application, with the context of the CMS in its extensions; an address nothing answers is a `CmsException` 404.
6. A response that carries a `CmsException` is answered by the error chain (below).
7. The cookies `csrf` and `locale` are appended when one is to be written.

| What `find()` gives | Answer |
|---|---|
| `Route::Redirect { url, status }` | the status, `Location: url` as it is written, no body |
| `Route::Special(special)` | `special.text(&scope, &uri, locale)`: 200 with the text, its `Content-Type`, its `Vary` when it has one; 404 without a body when there is no document — a response written by hand, not an error page |
| `Route::Page { element, handler, no_language }` | the page (below) |

## A page (`Cms::page()`)

| Step | What |
|---|---|
| 1 | with `locale`, when `no_language` is `false` and the element has a language the site handles: it becomes the language of the request, and the cookie `locale` is written. The type of the element carries `noLanguage` → nothing is set |
| 2 | with `xeo`, when the element has a slug: `XeoInjection::of_slug()`; with `md_alternate`, `with_markdown_alternate()`; `json_ld_transformer` is applied |
| 3 | the handler is called with the request as it came: method, headers, body |
| 4 | with `md_alternate`, when the element has a slug and the handler did not fail: `Link: <url>; rel="alternate"; type="text/markdown"` is appended |
| 5 | when the element has a slug, the handler did not fail and its answer is not a redirection (`StatusCode::is_redirection()`): `SsrRouting::negotiated_markdown(&uri, accept)` of `blackcube-ssr`; a route → the answer becomes the one of that special route, without the `Link` header; `Vary: Accept` is appended in both cases |

`accept` is the `Accept` header of the request in one line: its values joined by `, `.

The answers measured on the PHP middleware for 34 requests (`tests/support/php-ssr.json`, `process`) are replayed through an axum router in the four configurations `xeo` × `md_alternate`: status, headers, special documents byte for byte (`tests/routing.rs`). The measure was taken before a page was negotiated: the test expects `Vary: Accept` on a page in addition.

## Markdown on the path of the page

The page of a Content or of a Tag answers the document of `<path>.md` on its own path when the `Accept` header asks for markdown: `text/markdown` listed, with a quality that is not zero and not below the one of `text/html`; `*/*` does not ask for it (`blackcube-ssr`, `routing.md`). The answer is the one of the special route: 200, `text/markdown; charset=utf-8`, `Vary: Accept`, no `Link` header; 404 without a body when there is no document.

- The handler of the page answers first. A redirection it answers — `(StatusCode::FOUND, [(LOCATION, url)])`, `Redirect` of axum — is returned as it is, without `Vary`.
- Every other answer of the page carries `Vary: Accept`, HTML or markdown.
- A handler that fails (`CmsException`) is left to the error chain: no negotiation, no `Vary`.
- No option: it does not depend on `md_alternate`. With `special_paths.markdown_suffix` at `None` nothing is negotiated; `Vary: Accept` is still appended.

Cases of `tests/routing.rs`: three pages of the measured site asked with `Accept: text/markdown, text/html;q=0.9` answer the body measured on PHP for their `.md`; `text/html, text/markdown;q=0.9` keeps the page; a handler that answers 302 is answered 302 with and without the header, as are a redirection of a slug, `robots.txt`, a `.md` and a path nothing answers.

## SEO data

`CmsXeo(Option<XeoInjection>)`: public fields `uri`, `xeo`, `image_url`, `json_ld`, `markdown_alternate`; `head_tags()`, `meta_tags()`, `link_tags()`, `json_ld_scripts()`, `title()`, `language_id()` (ssr, `seo.md`). An `HtmlTag` is already escaped: it is written as it is (`<%- tag %>` with Sailfish). The crate writes no tag: the template of the application writes the head.

## Language (`src/locale.rs`, `src/accept_language.rs`)

Before the route is resolved, the first of:

1. the cookie `locale` (`LOCALE_COOKIE_NAME`), when the site handles its language;
2. the language of `Accept-Language`, when it is not empty and the site handles it;
3. the `CmsLocale` the application put in the extensions of the request;
4. `default_locale`;
5. none.

- The site handles the active `Language` rows (`supported_language_ids()` of ssr).
- A resolved content or tag sets the language of the request to its own and writes the cookie — `HttpOnly`, `SameSite=Lax`, `Path=/`, `Secure` on https, no lifetime; a special route, a redirect, an error page and an element whose type carries `noLanguage` do not.
- Language switch: a handler returns `(CmsLocale(Some(language)), response)`. When the site handles the language, the cookie is written; another language is ignored.
- `Accept-Language` is read as PHP reads it — `$accept === '' ? '' : (string) Locale::getPrimaryLanguage(Locale::acceptFromHttp($accept) ?: '')` — by the same library: `uloc_acceptLanguageFromHTTP()` on the locales of `ures_openAvailableLocales()`, then `uloc_getLanguage()`, through `rust_icu`. A header that matches no locale gives the language of the locale by default of ICU (the one of the environment of the process). As in PHP, a header longer than 157 bytes with a tag longer than 157 bytes is not read.
- Measured: the 178 headers of `tests/support/php-accept-language.json` (PHP on ICU 78.3, locale by default `fr_FR`) give the same language with ICU 78.3. With another version of ICU the answers are the ones of that version, as in PHP.

## Errors (`Cms::error_page()`)

What is an error: a response that carries a `CmsException` — returned by a handler or a route, made from any error by `?`, made from a panic, or answered by the CMS itself (404 nothing answers, 422 CSRF, 413 body too large to look for the token, 500 database). A response written by hand with an error status is left as it is.

The chain, the one of `YiiThrowableResponseFactory` and `YiiFallbackHandler` of `blackcube/ssr`:

1. `Handlers::error_page(&scope, status, locale)` of ssr: the handler of that exact status, else the first one whose range holds it, with the first content, then tag, whose type has its route — in the language of the request first, then in any. Found: the handler is called with the element, the Xeo of the element when `xeo` (`XeoInjection::of_element()`: no JSON-LD, no markdown version), the exception, and the request that failed without its body. Its status is replaced by the one of the error.
2. No handler, no element, or the page itself answered a `CmsException` (logged: `CMS error handler failed, default error page used instead: <message>`): the handler of `default_error()`, called with the exception and no element. Its status is replaced by the one of the error.
3. No handler by default, or it failed too (logged: `Default error handler failed, status answered alone: <message>`): the status alone, without a body. A 5xx is logged with its message.

An error page reads the language of the request; it does not set it. The markdown `Link` header is not announced for a page whose handler failed.

## CSRF (`src/csrf.rs`)

| | |
|---|---|
| Cookie | `CSRF_COOKIE_NAME` = `csrf`: the token, 24 random bytes in URL-safe base64, 32 characters of `[A-Za-z0-9_-]`; `HttpOnly`, `Path=/`, `SameSite=Lax`, `Secure` on https, no lifetime |
| Field of a form | `CSRF_PARAMETER_NAME` = `_csrf` |
| Header | `CSRF_HEADER_NAME` = `X-CSRF-Token` |
| Methods not checked | `GET`, `HEAD`, `OPTIONS` |
| Refusal | `CmsException` 422, answered by the error chain |

- `CsrfToken(token)`: the token of the visitor under a random mask, in URL-safe base64, 88 characters — the value to write in the page, another one at each extraction. The first one for a visitor without the cookie writes the cookie; a request has one token.
- Check: the `_csrf` field of the body when it is a non-empty string, else the header, unmasked, must be the token of the cookie; compared in constant time. A field a form gives twice is ignored.
- The field is looked for in a body `application/x-www-form-urlencoded` or `application/json`, read up to 2 MiB and given back to the handler as it was; a larger one is a 413. Any other body is left unread: its token travels in the header.
- The routes of the application are checked too.

Cases of `tests/routing.rs`: a first page writes one cookie and a masked token of 88 characters; a second masked token differs; the token in a form, in a JSON body, in the header, with an empty field → accepted; nothing sent, the raw token, a field written twice, no cookie, a cookie that is not a token → 422.
