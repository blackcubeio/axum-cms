# axum-cms — LLM index

**Role:** the binding of the Blackcube CMS for an axum application. One mount, `Cms::mount(router)`, routes a request to the handler of its page, answers the special routes and the redirects, keeps the language of the visitor, answers an error with the error pages of the CMS, writes and checks the CSRF token. `CmsSettings` reads the settings of the CMS from the environment and opens its connection. The port of `@blackcube/nestjs-cms`, on `blackcube-ssr` (routing core) and `blackcube-dcore` (models).

An application holds its handlers, its templates and its own routes only. A handler is an axum handler.

## Crate card

| | |
|---|---|
| Crate | `axum-cms`, edition 2024, `rust-version` 1.99 |
| Mount | `Cms`, `cms_routing`, `CmsOptions`, `JsonLdTransformer` |
| Handlers | `CmsHandlers<S>`, `CmsElements` |
| Parameters of a handler | `CmsElement`, `CmsContent`, `CmsTag`, `CmsSlug`, `CmsXeo`, `CmsScope`, `CmsLocale`, `CmsUri`, `CsrfToken`, `CmsException` |
| Error | `CmsException` |
| Settings | `CmsSettings`, `CmsSettingsError` |
| Constants | `LOCALE_COOKIE_NAME`, `CSRF_COOKIE_NAME`, `CSRF_PARAMETER_NAME`, `CSRF_HEADER_NAME` |
| Function | `type_name(route)` |
| Requires | `axum` 0.8, `blackcube-dcore` 1.0, `blackcube-ssr` 1.1, `sea-orm` 2 (MySQL), `tower-http` (`catch-panic`), `rust_icu_uloc` 5.8 |
| System library | ICU (ICU4C) with its development files, found by `pkg-config`; `libclang` for `bindgen` |
| Database | MySQL / MariaDB |
| Counterparts | `@blackcube/nestjs-cms` (NestJS), `blackcube/ssr` (PHP, its Yii binding) |
| License | BSD-3-Clause |

## Rules

1. One mount: `Cms::new(dcore, options, handlers)` once, then `cms.mount(router)`. No other layer is added by hand.
2. A handler is an `async fn` registered by route: `CmsHandlers::new().page("page", show)`. It is not a route of the `Router` and has no path.
3. A route is the `handler` column of a `Type`: an element is served by the handler whose route its type names.
4. A handler takes the page through the parameters of the crate (`CmsElement`, `CmsContent`, `CmsTag`…), mixed with the extractors of axum.
5. What a route serves is said when it is registered: `page()` (contents and tags), `content_page()`, `tag_page()`.
6. An error handler is `error(route, statuses, handler)`; `default_error(handler)` answers the errors the CMS has no page for.
7. A handler fails by returning a `CmsException`; any `std::error::Error` becomes a 500 with `?`. A response written by hand with an error status is not an error.
8. The scope of dcore of the request is the parameter `CmsScope`: there is no ambient scope.
9. A setting that is not given is read from the environment under the names of a PHP Blackcube application (`DB_USER`, `DB_PASSWORD`, `DB_HOST`, `DB_PORT`, `DB_DATABASE`, `DB_TABLE_PREFIX`, `APP_TIMEZONE`, `FILESYSTEM_LOCAL_PATH`). `Cms::from_settings()` builds dcore on them, its files included.
10. Every request but `GET`, `HEAD` and `OPTIONS` carries the CSRF token: field `_csrf` or header `X-CSRF-Token`.
11. `Cms::register_types()` is called by the application when it starts; nothing calls it for it.
12. The page of a Content or of a Tag answers its markdown version on its own path for `Accept: text/markdown`, unless its handler answers a redirection or fails (`request.md`).

## Parts

| File | Content | Read when |
|---|---|---|
| `cms.md` | `Cms`, `CmsOptions`, `CmsSettings`; what is mounted and in which order | mounting the CMS, configuring it |
| `handlers.md` | `CmsHandlers`, the parameters, `CmsException`, the types written at start | writing a handler |
| `request.md` | one request step by step: routing, special routes, SEO data, language, error pages, CSRF | reading the request in a handler, an error page, a form |
| `integration.md` | installation, ICU, what the application provides, tests, measurements, differences with NestJS and PHP | installing, testing |
| `extension.md` | extension points, what is not extensible | going beyond the options |
