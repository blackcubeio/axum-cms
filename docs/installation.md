# Installation

## Cargo

```toml
[dependencies]
axum = "0.8"
axum-cms = "1.0"
blackcube-dcore = "1.0"
blackcube-fileprovider = "1.2"
```

`blackcube-fileprovider` is named for its image driver, a feature of its own that is on by default: without it among
the dependencies of the application, an image comes out as it was stored.

## ICU

The `Accept-Language` header is read by ICU, the library PHP reads it with, through `rust_icu`. ICU (ICU4C) must be
installed with its development files where the application is built, and be present where it runs. The build finds
it with `pkg-config` and reads its headers with `bindgen`, which needs `libclang`.

```bash
# Debian, Ubuntu
apt-get install libicu-dev pkg-config clang

# macOS, Homebrew: ICU is not linked in the default paths
brew install icu4c pkg-config
export PKG_CONFIG_PATH="$(brew --prefix icu4c)/lib/pkgconfig"
```

A header gives the same language as in PHP for the same version of ICU.

## Mount

```rust,no_run
use axum::Router;
use axum_cms::{Cms, CmsElement, CmsHandlers, CmsOptions, CmsSettings};

async fn show(CmsElement(element): CmsElement) -> String {
    element.name().to_owned()
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let options = CmsOptions {
        excluded_prefixes: vec!["assets/".to_owned()],
        xeo: true,
        md_alternate: true,
        ..CmsOptions::default()
    };
    let handlers = CmsHandlers::new().page("page", show);
    let cms = Cms::from_settings(&CmsSettings::default(), options, handlers).await?;

    cms.register_types().await?;

    let application = cms.mount(Router::new());
    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000").await?;

    axum::serve(listener, application).await?;

    Ok(())
}
```

`Cms::from_settings()` builds the CMS on its settings — the connection, the files of the contents, the cache of the
derived files. `Cms::mount(router)` takes the router of the application, with its own routes, and returns the one to
serve. `Cms` is built once and cloned freely.

An application that builds dcore itself — another storage of its files, a cache of its queries — gives it to
`Cms::new(dcore, options, handlers)`.

## Options

`CmsOptions`, the options of the pages. Everything has a default: `..CmsOptions::default()`.

| Option | Default | |
|---|---|---|
| `excluded_prefixes` | none | paths the CMS leaves alone, without their leading slash |
| `xeo` | `false` | builds the SEO data of a page |
| `json_ld_transformer` | `None` | receives the JSON-LD objects of a page and returns the ones to use |
| `md_alternate` | `false` | announces the markdown version of a page, in its head and in a `Link` header |
| `special_paths` | `robots.txt`, `sitemap.xml`, `llms.txt`, `llms-full.txt`, `.md` | `SpecialPaths` of `blackcube-ssr`; `None` for one: it is not served |
| `default_locale` | `None` | the language of a request that asks for none the site handles |
| `locale` | `true` | `false` leaves the language of a request to the application |
| `cache_folder` | `None`; the one of the settings with `Cms::from_settings()` | the folder of the derived files and its URL (`CmsCacheFolder`): the CMS serves it and leaves the paths under its URL alone |

## Settings

`CmsSettings` holds the settings of the CMS. A setting that is not given is read from the environment of the
application, under the names a PHP Blackcube application reads: the two share one `.env`.

| Field | Without it | What it is |
|---|---|---|
| `database_url` | `DB_USER`, `DB_PASSWORD`, `DB_HOST` (`127.0.0.1`), `DB_PORT` (`3306`), `DB_DATABASE` | `mysql://login:password@host:port/databaseName` |
| `table_prefix` | `DB_TABLE_PREFIX`, else none | the prefix of the tables |
| `timezone` | `APP_TIMEZONE`, else the one of the database server | the time zone the publication dates of the contents are compared in: a name the database server knows (`Europe/Paris`), or an offset (`+01:00`) |
| `filesystem_path` | `FILESYSTEM_LOCAL_PATH` | the folder the files of the contents are stored in (`@blfs`) |
| `temporary_path` | `runtime/tmp` | the folder an upload lands in (`@bltmp`) |
| `cache_path` | `public/cache` | the folder the derived files are written in |
| `cache_url` | `/cache` | the URL that folder is served under |

The folders that have a default are under the one the application is started from. Without `DB_USER`, `DB_DATABASE` or
`FILESYSTEM_LOCAL_PATH`, and without the field that stands for them, the application does not start.

`CmsSettings::dcore()` builds dcore with these settings: `connect()` opens the connection and gives dcore the prefix of
the tables, `file_provider()` gives the two filesystems and `cache_file()` the cache of the derived files. The
environment is the one of the process: an application that keeps it in a `.env` file loads it first (`dotenvy`).

`CmsSettings::is_debug()` reads `APP_DEBUG`, and `CmsSettings::is_enabled(name)` a flag of the application — on for
`true`, `1` and `yes`.

## What the CMS does

| | |
|---|---|
| Pages | Routing, special routes, redirects, language, error pages. |
| Types | `Cms::register_types()` writes a type for each route no type carries: the application calls it when it starts. |
| Proxy | The scheme and the host of a request are the ones the visitor asked: `X-Forwarded-Proto` and `X-Forwarded-Host` are read first. |
| Derived files | `cache_path` is served under `cache_url`, and the CMS leaves the paths under `cache_url` alone. A file that is not there is a 404 as any other. |
| CSRF | See [request.md](request.md). |
| Panics | A handler that panics answers a 500, as any error. |

The CSRF token is checked before the routing of the pages. A request no handler answers goes on to the routes of the
application, which answer it as usual; an address nothing answers is a 404. Each request has its own scope of dcore
(`CmsScope`).

To find the `_csrf` field of a form, the body of a request that changes something is read when it is a form
(`application/x-www-form-urlencoded`) or JSON, up to 2 MiB, then given back to the handler as it was. A larger one is
refused (413).

`cms_routing` is the CMS as a middleware, for an application that mounts it itself:
`router.layer(axum::middleware::from_fn_with_state(cms, cms_routing))`. `mount()` adds the 404 of the addresses
nothing answers and the 500 of the routes that panic.

## Tests

```bash
cargo test
```

The tests need ICU (above) and a MySQL / MariaDB database: `DB_URL`
(`mysql://login:password@host:port/databaseName`) in a `.env` file (see `.env.example`). They drop and create tables
of their own, named `rustCms_…`, with the rows the migrations of the PHP write; the tests of one file take a lock and
run one at a time. No mock.

`tests/support/php-ssr.json` is what the PHP answered for the same requests on the same site, and
`tests/support/php-accept-language.json` what its ICU read of 178 `Accept-Language` headers; both are copied from the
Node packages. A measurement is never edited to make a test pass: a red test means the Rust no longer agrees with the
PHP. The examples of the README and of these pages are compiled by `cargo test`.
