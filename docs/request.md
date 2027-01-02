# The request: SEO, language, CSRF

## SEO data

With `xeo`, the routing builds the SEO data of the page and gives them to its handler: `CmsXeo` holds the
`XeoInjection` of `blackcube-ssr` — the Xeo of the page, its JSON-LD objects, the URL of its image. `head_tags()`
gives the tags of the head, already escaped: a template writes them as they are. With `md_alternate`, the tags
announce the markdown version of the page, and the answer carries `Link: <…>; rel="alternate"; type="text/markdown"`.

The page of a Content or of a Tag also answers its markdown version on its own path, when the `Accept` header of the
request asks for it:

```text
GET /about
Accept: text/markdown

200 OK
Content-Type: text/markdown; charset=utf-8
Vary: Accept
```

- The document is the one of `/about.md`.
- Markdown is asked for when `text/markdown` is listed with a quality that is not zero and not below the one of
  `text/html`. `*/*` and `text/*` do not ask for it: a browser keeps the HTML page.
- The handler of the page answers first. When it answers a redirection (a 3xx status), the redirection is returned
  as it is.
- Every other answer of the page, HTML or markdown, carries `Vary: Accept`.

There is no option, and `md_alternate` does not change it.

```rust
use axum::response::Html;
use axum_cms::{CmsElement, CmsXeo};

async fn show(CmsElement(element): CmsElement, CmsXeo(xeo): CmsXeo) -> Html<String> {
    let head_tags: Vec<String> = xeo
        .map(|xeo| xeo.head_tags().iter().map(ToString::to_string).collect())
        .unwrap_or_default();

    Html(format!("<html><head>{}</head><body>…</body></html>", head_tags.join("\n")))
}
```

The CMS writes no tag by itself: the template of the application writes the head.

## Language

The language of a request is `CmsLocale`; it is `None` when no language is set and the CMS has no `default_locale`.

- Before the route is resolved: the language of the cookie `locale` when the site handles it, else the one of
  `Accept-Language` when the site handles it, else the one the application gave, else `default_locale`, else none.
  `llms.txt`, `llms-full.txt` and the error pages are given in this language.
- When a content or a tag is resolved: its language, when the site handles it. It is written in the cookie `locale`
  (`HttpOnly`, `SameSite=Lax`, `Path=/`, `Secure` on https, no lifetime).
- When the type of that element carries `noLanguage`: nothing is set, the language read before the route stays and
  the cookie is left as it is. A language router is such an element: its handler reads the language of the request
  and redirects to the home page of that language.

The site handles the active `Language` rows. `Accept-Language` is read by ICU, as PHP reads it: see
[installation.md](installation.md).

A language switch returns the language with its answer: it is kept in the cookie when the site handles it, and
ignored otherwise.

```rust
use axum::extract::Path;
use axum::response::Redirect;
use axum_cms::CmsLocale;

async fn switch_language(Path(language): Path<String>) -> (CmsLocale, Redirect) {
    (CmsLocale(Some(language)), Redirect::to("/"))
}
```

An application that chooses the language itself puts a `CmsLocale` in the extensions of the request before the CMS —
in a middleware added after `mount()` —: it is the language of a request whose cookie and browser ask for none.

## CSRF

`CsrfToken` gives the token of the visitor to write in a page: in a hidden field named `_csrf` of a form, or in a
meta a script reads to send it back in the `X-CSRF-Token` header. The token is kept in the cookie `csrf`, which the
scripts do not read; what is written in a page is the token under a random mask, another one each time.

```rust
use axum::http::Method;
use axum::response::Html;
use axum_cms::CsrfToken;

async fn contact(method: Method, CsrfToken(token): CsrfToken) -> Html<String> {
    match method == Method::POST {
        true => Html("<p>Sent</p>".to_owned()),
        false => Html(format!(
            r#"<form method="post"><input type="hidden" name="_csrf" value="{token}"><button>Send</button></form>"#
        )),
    }
}
```

Every request but a `GET`, a `HEAD` or an `OPTIONS` is checked, the ones of the routes of the application included:
the token of its `_csrf` field, else of its `X-CSRF-Token` header, must be the one of its cookie. A request that
fails is answered the status 422, as any error: by the error page of the CMS for that status when there is one.
