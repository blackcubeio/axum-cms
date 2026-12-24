# axum-cms — Handlers

## A handler

```rust,ignore
async fn show(State(site): State<Site>, CmsElement(element): CmsElement) -> String {
    format!("{} — {}", element.name(), site.name)
}

let handlers: CmsHandlers = CmsHandlers::<Site>::new().page("page", show).with_state(site);
```

An ordinary axum handler (`axum::handler::Handler<T, S>`). It answers every method (`axum::routing::any`): `Method` tells a `GET` from the `POST` of a form.

## `CmsHandlers<S = ()>` (`src/handlers.rs`)

| Method | Registers |
|---|---|
| `CmsHandlers::new()` | an empty registry; name `S` when the handlers take a `State` (`CmsHandlers::<Site>::new()`) |
| `page(route, handler)` | a route whose pages are contents or tags |
| `content_page(route, handler)` | a route whose pages are contents: the type written for it allows no tag |
| `tag_page(route, handler)` | a route whose pages are tags: the type written for it allows no content |
| `error(route, statuses, handler)` | the page of an error; `statuses` is `404` or `500..=599` (`ErrorStatuses` of `blackcube-ssr`) |
| `default_error(handler)` | the error handler by default: no route, no type, no element |
| `with_state(state) -> CmsHandlers<()>` | gives every handler the state; what `Cms::new()` takes |

- A route is the `handler` column of the types it serves. It is not a URL.
- A route registered twice keeps the last handler, at the place of the first.
- `CmsElements` (`ContentsAndTags`, `Contents`, `Tags`) is what a route serves; it only decides what the type written at start allows. The routing itself serves whatever element the type is given to.
- Each handler is wrapped in `CatchPanicLayer` of `tower-http`: a panic is a `CmsException` 500 whose message is the one of the panic, logged (`A handler panicked: …`).

## Parameters (`src/context.rs`)

Tuple structs with one public field; extractors (`FromRequestParts`), rejection `CmsException`.

| Parameter | Field | Where |
|---|---|---|
| `CmsElement` | `Element` of dcore (`Element::Content(content::Model)`, `Element::Tag(tag::Model)`) | a page, an error page |
| `CmsContent` | `content::Model`; on a tag: 500 `Handler expects Content but element is Tag` | a page, an error page |
| `CmsTag` | `tag::Model`; on a content: 500 `Handler expects Tag but element is Content` | a page, an error page |
| `CmsSlug` | `Option<slug::Model>`: read from the database at each use; `None` when the element has no slug | a page, an error page |
| `CmsXeo` | `Option<XeoInjection>` of ssr; `None` without the option `xeo`, or for a page without a slug | a page, an error page |
| `CmsScope` | `DcoreScope`: the one of the request, `Clone` is the same scope | everywhere under the mount |
| `CmsLocale` | `Option<String>` | everywhere under the mount |
| `CmsUri` | `RequestUri` of ssr: `scheme`, `hostname`, `path` | everywhere under the mount |
| `CsrfToken` | `String`: the masked token, another one at each extraction | everywhere under the mount |
| `CmsException` | the error whose page is being built; `Option<CmsException>` elsewhere | an error handler |

- `CmsElement`, `CmsContent` or `CmsTag` outside a page (a route of the application, the error handler by default): 500 `Handler expects Content|Tag but the request is not a page of the CMS` (`Content`, `Tag`). `CmsSlug` and `CmsXeo` are `None` there.
- `CmsException` as a plain parameter outside an error handler: 500 `Handler expects CmsException but the request is not answered by an error page`.
- Outside the mount, every parameter is a 500: `The CMS is not mounted on this route`.
- `CmsLocale` is also a response part (`IntoResponseParts`): returned with a response it is a language switch (`request.md`).

## `CmsException` (`src/exception.rs`)

| Member | |
|---|---|
| `CmsException::new(status: StatusCode, message: impl Into<String>)` | |
| `CmsException::of(status)` | the message is the reason of the status (`Not Found`) |
| `status()`, `message()`, `is_server_error()` | |
| `impl<E: std::error::Error + Send + Sync + 'static> From<E>` | any error is a 500 whose message is `error.to_string()`: `?` in a handler that returns `Result<_, CmsException>` |
| `IntoResponse` | the status without a body, the exception kept in the extensions of the response: that is what the CMS reads to answer the error page |
| `Display`, `Clone`, `PartialEq` | `Display` is the message. It is not a `std::error::Error`, so that the conversion above holds for every error |

A handler with its own error type converts it into a `CmsException` in its `IntoResponse`, or returns `Result<_, CmsException>` and maps (`map_err`) the errors that are not a 500.

## Types written at start (`src/types.rs`)

`cms.register_types().await`, for each route of `page()`, `content_page()`, `tag_page()` and `error()`, when no `Type` has `handler` = the route:

| Column | Value |
|---|---|
| `handler` | the route |
| `name` | `type_name(route)`: the route in words, lower case |
| `contentAllowed` | `true` unless `tag_page()` |
| `tagAllowed` | `true` unless `content_page()` |

- A type that carries the route is left as it is. No type is changed, no type is deleted.
- When another type already has the name: nothing is written, `Route "<route>": no type was written, a type named "<name>" carries another handler` is logged as a warning.
- The write is one transaction. When it fails and the route is carried meanwhile (two applications starting together), the failure is ignored; otherwise it is returned.
- `default_error()` has no route: no type is written for it.

`type_name()`, the values `buildName()` of `@blackcube/nestjs-cms` gives:

| Route | Name |
|---|---|
| `not-found` | `not found` |
| `serverError` | `server error` |
| `error-404` | `error 404` |
| `blog.post` | `blog post` |
| `page_list` | `page list` |
| `HTMLPage` | `html page` |
