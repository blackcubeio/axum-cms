# axum-cms — Integration

## Split

| Crate | Role |
|---|---|
| `sea-orm` | connection, queries |
| `blackcube-dcore` | the models of the CMS, the scope of a request, links, Xeo, text services |
| `blackcube-ssr` | registry, resolution of a request, SEO tags, special texts — no HTTP |
| `blackcube-fileprovider` | the files of the contents, the cache of the derived images |
| `axum-cms` | the axum binding: mount, handlers, parameters, error chain, language, CSRF, settings, the derived files served |
| the application | its handlers, its templates, its own routes |

## Installation

```toml
[dependencies]
axum = "0.8"
axum-cms = "1.0"
blackcube-dcore = "1.0"
blackcube-fileprovider = "1.2" # its image driver, a default feature: without it an image comes out as it was stored
tokio = { version = "1", features = ["macros", "net", "rt-multi-thread"] }
```

ICU (ICU4C) with its development files where the application is built, the library where it runs; the build finds it with `pkg-config` and generates its bindings with `bindgen` (`libclang`). Debian: `apt-get install libicu-dev pkg-config clang`. Homebrew: `brew install icu4c pkg-config`, then `PKG_CONFIG_PATH="$(brew --prefix icu4c)/lib/pkgconfig"`. The features of `rust_icu_sys` say how to build without `bindgen`.

## What the application provides

| What | How |
|---|---|
| the settings | fields of `CmsSettings`, or the environment: `DB_USER`, `DB_DATABASE`, `FILESYSTEM_LOCAL_PATH` required; `DB_PASSWORD`, `DB_HOST`, `DB_PORT`, `DB_TABLE_PREFIX`, `APP_TIMEZONE` optional. A `.env` file is loaded by the application (`dotenvy`) |
| dcore | nothing with `Cms::from_settings()`; else `Dcore::new(DcoreConfiguration::new(database).with_file_provider(…).with_cache_file(…))` given to `Cms::new()` |
| the folders | `FILESYSTEM_LOCAL_PATH` holds the stored files; `runtime/tmp` and `public/cache` are made when they are not there |
| a database | the tables of a Blackcube CMS, written by the migrations of the PHP packages: this crate writes rows of `types` only |
| the handlers | `CmsHandlers`: one route for each type of page, the error handlers, the error handler by default |
| the templates | whatever renders its pages (Sailfish…); the head written from `CmsXeo` |
| the mount | `cms.mount(router)`, after `cms.register_types().await` |
| logging | a `tracing` subscriber: the crate logs with `tracing::error!` and `tracing::warn!` |

```rust,ignore
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::dotenv().ok();

    let handlers = CmsHandlers::new().page("page", show);
    let cms = Cms::from_settings(&CmsSettings::default(), CmsOptions::default(), handlers).await?;

    cms.register_types().await?;

    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000").await?;

    axum::serve(listener, cms.mount(Router::new())).await?;

    Ok(())
}
```

## Sharing an installation with PHP

The environment names are the ones a PHP Blackcube application reads: both applications run on one `.env`, one database and one folder of stored files; the derived files carry the names the PHP gives them. The administration is the PHP one. The language and the CSRF token are kept in cookies here and in the session in PHP: they are not shared.

## Tests

`cargo test`: `tests/routing.rs` (10 tests, real requests through an axum `Router` with `tower::ServiceExt::oneshot`), 5 unit tests (`src/settings.rs`, `src/options.rs`, `src/accept_language.rs`), and the examples of `README.md` and `docs/` compiled as doctests.

- They need ICU and a database: `DB_URL` (`mysql://login:password@host:port/databaseName`) in `.env` (see `.env.example`). They drop and create tables of their own, prefixed `rustCms_`; the stored files of the measure and the cache of files are in a temporary folder; the tests take a lock and run one at a time. No mock.
- `tests/routing.rs` holds a whole application on `Cms` — handlers, error handlers, a language switch, routes of the application: an example to read.

## Measurements (`tests/support`)

| File | Content |
|---|---|
| `php-ssr.json` | what PHP answered: `process` (34 requests in 4 configurations), `languages`, `acceptLanguage`… — the file of `@blackcube/ssr` |
| `php-accept-language.json` | 178 `Accept-Language` headers and what the ICU of PHP reads of them — the file of `@blackcube/nestjs-cms` |
| `php-tables.json` | the tables the migrations of PHP write |
| `node-seo-site.json` | the rows of the measured site |

A measurement is copied as it is, never edited to make a test pass.

## Differences of form with NestJS and PHP

| | PHP | NestJS | Here |
|---|---|---|---|
| Mounting | each package brings its configuration | one module | `Cms::mount(router)` |
| A handler | a class or a method | a method of a provider | an axum handler function |
| Finding the handlers | a scan of the source files, cached | the providers, read at start | registered by route in `CmsHandlers` |
| What a handler is given | read from the type of the parameter | a parameter decorator | an extractor |
| What a route serves | read from the handler | read from the decorators | said at registration: `page`, `content_page`, `tag_page` |
| The scope of dcore | the request | ambient (`Dcore.scope()`) | the parameter `CmsScope` |
| An error | a thrown `Throwable` | a thrown exception | a returned `CmsException`; `?`; a panic |
| No error page in the CMS | the page of the framework | the answer of Nest | the error handler by default, else the status alone |
| Types | none written | written at bootstrap | written by `register_types()`, called by the application |
| Language, CSRF token | the session | cookies `locale`, `csrf` | cookies `locale`, `csrf` |
| `Accept-Language` | ICU (`intl`) | a port of ICU in `@blackcube/php-compat` | ICU (`rust_icu`) |
| Settings | `AppEnvironment` | options or the environment | `CmsSettings` or the environment |

## Not ported

- `configHandlers` / `configErrorHandlers`: `CmsHandlers` is already built by the code of the application.
- The administration (dboard) and the migrations: they stay in PHP.
- A session.
