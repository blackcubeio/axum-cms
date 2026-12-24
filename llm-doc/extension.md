# axum-cms — Extension

## Extension points

| Need | Point |
|---|---|
| a page type | `CmsHandlers::page(route, handler)` (or `content_page`, `tag_page`); the type is written by `register_types()` |
| an error page | `CmsHandlers::error(route, statuses, handler)`, and an element of that type in the administration |
| a page for the errors the CMS has none for | `CmsHandlers::default_error(handler)` |
| paths the CMS leaves alone | `CmsOptions::excluded_prefixes` |
| other paths for the special routes, or none | `CmsOptions::special_paths` |
| the JSON-LD of a page changed | `CmsOptions::json_ld_transformer` |
| the language chosen by the application | `locale: false`; or a `CmsLocale` put in the extensions of the request by a layer added after `mount()`; or a language switch: `(CmsLocale(Some(language)), response)` |
| the state of the application in a handler | `CmsHandlers::<S>::new()…with_state(state)` and the `State` extractor |
| layers on a handler | none on `CmsHandlers`; a layer added after `mount()` covers the whole application, the pages included |
| another value read from the request in a handler | an extractor of the application (`FromRequestParts`), built on the parameters of the crate |
| the application's own routes | the router given to `mount()`: a request no handler of the CMS answers goes on to them |
| another connection, a cache of the queries, another storage of the files (S3…) | `Dcore` is built by the application (`DcoreConfiguration`) and given to `Cms::new()`; `CmsSettings` is optional |
| other folders for the files, another URL for the derived files | the fields of `CmsSettings` |
| the derived files served by another server | `Cms::new()` with `cache_folder: None`, or a `cache_url` that is not a path of the site |
| the CMS without the 404 nor the panics | `cms_routing` as a middleware |
| a flag of the application | `CmsSettings::is_enabled(name)` |

## An extractor of the application

```rust,ignore
pub struct PageTitle(pub String);

impl<S: Send + Sync> FromRequestParts<S> for PageTitle {
    type Rejection = CmsException;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<PageTitle, CmsException> {
        let CmsElement(element) = CmsElement::from_request_parts(parts, state).await?;
        let CmsXeo(xeo) = CmsXeo::from_request_parts(parts, state).await?;
        let title = xeo.as_ref().and_then(|xeo| xeo.title()).unwrap_or(element.name()).to_owned();

        Ok(PageTitle(title))
    }
}
```

It declares nothing to the registry: what a route serves is said by `page()`, `content_page()` or `tag_page()`.

## Internal

- The context of a request (`CmsContext`, `src/context.rs`) is kept in the extensions of the request for the parameters: it is not public.
- A `CmsException` in the extensions of a response is what the CMS reads to answer the error chain; a `CmsLocale` there is a language switch.

## Not extensible

- The web framework: axum 0.8. The database: MySQL / MariaDB through sea-orm.
- A handler answers every method: no handler by method.
- The special routes and the redirect are answered by the crate: their documents come from `blackcube-ssr`, no handler replaces them.
- The names of the cookies (`locale`, `csrf`), of the CSRF field (`_csrf`) and header (`X-CSRF-Token`), and the safe methods are constants: no option.
- The cookies have no lifetime: they last the session of the browser.
- The proxy is trusted (`X-Forwarded-Proto`, `X-Forwarded-Host`): no option.
- The size a body is read up to, to find the CSRF field: 2 MiB, no option.
- The locale by default of ICU, which answers a header that matches nothing, is the one of the environment of the process.
- A type written at start is never updated nor deleted by the crate.
