# Handlers

## Writing a handler

A handler is an axum handler: an `async fn` that takes extractors and returns a response. `State`, `Query`, `Form`,
`Method`, the headers work as in any route, and so does everything a route may return. `CmsHandlers` gives it the
route the types of the CMS name: a route is the `handler` column of a type, not a URL.

```rust
use axum::extract::State;
use axum_cms::{CmsElement, CmsHandlers};

#[derive(Clone)]
struct Site {
    name: String,
}

async fn show(State(site): State<Site>, CmsElement(element): CmsElement) -> String {
    format!("{} — {}", element.name(), site.name)
}

fn handlers(site: Site) -> CmsHandlers {
    CmsHandlers::<Site>::new().page("page", show).with_state(site)
}
```

The same handler answers every method: a page of the CMS is asked by its URL, `Method` tells the `GET` from the
`POST` of a form. `with_state()` gives the handlers the state of the application; `Cms::new()` takes them once they
have it.

### What a route serves

| Registered with | The pages of the route are | The type written for it allows |
|---|---|---|
| `page(route, handler)` | contents or tags | both |
| `content_page(route, handler)` | contents | contents only |
| `tag_page(route, handler)` | tags | tags only |
| `error(route, statuses, handler)` | the page of an error | both |

### What a handler is given

A page of the CMS is a published content or a published tag. A parameter says what the handler takes of it. A
handler takes as many of them as it needs, in any order, with the extractors of axum.

| Parameter | It holds | Take it when |
|---|---|---|
| `CmsElement(element)` | `Element` of `blackcube-dcore`: the page, a content or a tag | the route serves both; `match` tells them apart |
| `CmsContent(content)` | `content::Model`: the content of the page | the route serves contents only |
| `CmsTag(tag)` | `tag::Model`: the tag of the page | the route serves tags only |
| `CmsSlug(slug)` | `Option<slug::Model>`: the host and the path of the page, `None` when it has no slug | the handler needs the URL of the page |
| `CmsXeo(xeo)` | `Option<XeoInjection>` of `blackcube-ssr`: the SEO data of the page, `None` without the option `xeo` | the handler writes the head of the page |
| `CmsScope(scope)` | `DcoreScope`: the scope of dcore of the request | the handler reads the CMS: blocs, menus, links |
| `CmsLocale(locale)` | `Option<String>`: the language of the request | the handler translates |
| `CmsUri(uri)` | `RequestUri` of `blackcube-ssr`: the scheme, the host and the path the visitor asked | the handler builds URLs |
| `CsrfToken(token)` | `String`: the token to write in a form | the page holds a form |
| `CmsException` | the error an error handler answers; `Option<CmsException>` is `None` in any other handler | the handler is an error page |

- `CmsContent` on a page that is a tag, or `CmsTag` on a page that is a content, is an error:
  `Handler expects Content but element is Tag`. The request is answered with the status 500.
- `CmsElement`, `CmsContent` and `CmsTag` are the ones of a page: in a route of the application the request fails
  the same way. `CmsSlug` and `CmsXeo` are `None` there.
- `CmsScope`, `CmsLocale`, `CmsUri` and `CsrfToken` are given to the routes of the application too.

`Element` is what the helpers of dcore work with: `element.route()` is the reference a `route` field of a bloc or of
a menu holds, `element.name()`, `element.language_id()`, `element.slug_id()`.

## Types

`Cms::register_types()`, called when the application starts, writes a type for each route of the handlers no type
carries yet. The administration then lists the type, and gives it its blocs.

| Column | Value |
|---|---|
| `handler` | the route |
| `name` | the route in words: `not-found` gives `not found`, `serverError` gives `server error` |
| `contentAllowed`, `tagAllowed` | what the route serves, see above |

- A type that carries the route is left as it is: its name, what it allows and its blocs belong to the
  administration. No type is changed, no type is deleted.
- When another type already has the name, nothing is written and it is logged.

## Errors

A handler fails by returning a `CmsException`: a status and what happened. Any error becomes one with `?` — a 500
whose message is the one of the error —, and a handler that panics answers a 500 too.

```rust
use axum::http::StatusCode;
use axum_cms::{CmsContent, CmsException};

async fn article(CmsContent(content): CmsContent) -> Result<String, CmsException> {
    let notes = std::fs::read_to_string("notes.txt")?;

    match content.name {
        Some(name) => Ok(format!("{name}\n{notes}")),
        None => Err(CmsException::new(StatusCode::NOT_FOUND, "This article has no name")),
    }
}
```

`CmsException::of(status)` is the status alone, with its reason as message (`Not Found`).

## Error pages

A route nothing answers (404), a request without its CSRF token (422), a `CmsException` a handler returns, an error,
a panic: each is answered as the PHP answers an exception.

1. **The error page of the CMS.** The error handler of the status, with the first element of the CMS whose type
   names the route of that handler — in the language of the request when there is one. It is a page like any other:
   a handler and its template, a type that carries the route, an element of that type in the administration.
2. **The error handler by default of the application**, when the CMS has no page: no handler for the status, no
   element of its type, or a page that failed. It is given the error, not an element.
3. **The status alone**, without a body, when the application gave no handler by default.

```rust
use axum_cms::{CmsContent, CmsException, CmsHandlers};

async fn not_found(CmsContent(content): CmsContent, exception: CmsException) -> String {
    format!("{}: {}", content.name.unwrap_or_default(), exception.message())
}

async fn server_error(CmsContent(content): CmsContent) -> String {
    content.name.unwrap_or_default()
}

async fn any_error(exception: CmsException) -> String {
    format!("{}", exception.status())
}

fn handlers() -> CmsHandlers {
    CmsHandlers::new()
        .error("error-404", 404, not_found)
        .error("error-5xx", 500..=599, server_error)
        .default_error(any_error)
}
```

- An error handler says which statuses it answers: one status, or a range. For a status, the handler of that exact
  code is taken, else the first one whose range holds it.
- The status of the answer is the one of the error, whatever the handler returns.
- When the error page of the CMS itself fails, `CMS error handler failed, default error page used instead` is
  logged and the error handler by default answers. When that one fails too, it is logged and the status is answered
  alone.
- A 500 nothing renders is logged with its message.
- An error page carries the Xeo of its own element, no JSON-LD and no markdown version. It reads the language, it
  does not set it.
- A response a route writes by hand with an error status is left as it is: only a `CmsException` is an error.
