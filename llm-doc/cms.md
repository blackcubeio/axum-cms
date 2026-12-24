# axum-cms — The mount

## `Cms` (`src/cms.rs`)

| Member | Behaviour |
|---|---|
| `Cms::new(dcore: Dcore, options: CmsOptions, handlers: CmsHandlers<()>) -> Cms` | built once; `Clone` (an `Arc`). Builds the `SsrRouting` of `blackcube-ssr` with `excluded_prefixes` and `special_paths`, and the registry of the handlers |
| `cms.mount(router: Router) -> Router` | `router.fallback(404)`, then `CatchPanicLayer` of `tower-http`, then the middleware `cms_routing` outermost |
| `cms_routing(State<Cms>, Request, Next) -> Response` | the CMS as a middleware: `router.layer(axum::middleware::from_fn_with_state(cms, cms_routing))`, without the 404 nor the panics |
| `cms.dcore() -> &Dcore` | the CMS given to `new()` |
| `cms.register_types().await -> Result<(), DcoreError>` | `src/types.rs`, see `handlers.md` |

```rust,ignore
let cms = Cms::new(dcore, CmsOptions { xeo: true, md_alternate: true, ..CmsOptions::default() }, handlers);

cms.register_types().await?;

let application = cms.mount(Router::new().route("/api/ping", get(ping)));
```

The routes of the application are the ones of the router given to `mount()`: a route added to the returned router afterwards is outside the CMS (no scope, no CSRF check, no error page).

## `CmsOptions` (`src/options.rs`)

Public fields, `Default`, `Clone`.

| Field | Default | Effect |
|---|---|---|
| `excluded_prefixes: Vec<String>` | empty | paths the CMS leaves alone, without their leading slash (`assets/`, `api/`) |
| `xeo: bool` | `false` | the SEO data of a page are built and given to its handler (`CmsXeo`) |
| `md_alternate: bool` | `false` | a page announces its markdown version: in its head tags, and in a `Link` header |
| `special_paths: SpecialPaths` | `robots.txt`, `sitemap.xml`, `llms.txt`, `llms-full.txt`, `.md` | fields `robots`, `sitemap`, `llms`, `llms_full`, `markdown_suffix`; `None` for one: it is not served |
| `default_locale: Option<String>` | `None` | the language of a request that asks for none the site handles; not checked against the `Language` rows |
| `locale: bool` | `true` | `false`: the routing neither reads nor sets the language, `default_locale` included |
| `json_ld_transformer: Option<JsonLdTransformer>` | `None` | `Arc<dyn Fn(Vec<Value>) -> Vec<Value> + Send + Sync>`: the JSON-LD objects to use |

## `CmsSettings` (`src/settings.rs`)

Public fields, all `Option<String>`, `Default`. A field that is `None` is read from the environment of the process.

| Field | Without it | Method |
|---|---|---|
| `database_url` | `mysql://<DB_USER>:<DB_PASSWORD>@<DB_HOST>:<DB_PORT>/<DB_DATABASE>`, login and password percent-encoded as `encodeURIComponent` does; `DB_PASSWORD` defaults to empty, `DB_HOST` to `127.0.0.1`, `DB_PORT` to `3306` | `database_url() -> Result<String, CmsSettingsError>` |
| `table_prefix` | `DB_TABLE_PREFIX`, else `""` | `table_prefix() -> String` |
| `timezone` | `APP_TIMEZONE`; absent or empty, nothing is set: the zone of the server is kept. The zone of the MySQL session, so of `NOW()`, which the publication dates are compared with | `timezone() -> Option<String>` |

- `connect().await -> Result<DatabaseConnection, CmsSettingsError>`: opens the sea-orm connection with the address and the time zone, and gives dcore the prefix (`set_table_prefix`).
- `CmsSettingsError::Missing("DB_USER")` / `Missing("DB_DATABASE")`: `The environment does not name DB_USER`. `TablePrefix`: `Another table prefix was already given to this process` — a process works on one prefix. `Database(DbErr)`.
- `CmsSettings::is_enabled(name) -> bool`: `true` when the variable is `true`, `1` or `yes`, in any case; a variable the environment does not name is off. `CmsSettings::is_debug()` is `is_enabled("APP_DEBUG")`.
- The crate loads no `.env`: the application does it (`dotenvy::dotenv()`) before `connect()`.

Percent-encoding measured against `encodeURIComponent` of Node, 2026-12-24: login `cms user`, password `p@ss:w/rd!*'()~é` → `mysql://cms%20user:p%40ss%3Aw%2Frd!*'()~%C3%A9@127.0.0.1:3306/blackcube`.

## What happens, and when

| When | What | Source |
|---|---|---|
| start | `CmsSettings::connect()`, `Dcore::new()`, `Cms::new()`, `register_types()`, `mount()` — all called by the application | |
| each request | the scope of dcore is opened (`dcore.scope(None)`), the address is read, the CSRF token of the visitor is read from its cookie | `Cms::respond()` |
| | the CSRF token is checked, the language is read, the route is resolved, the handler answers or the request goes on | `Cms::answer()` |
| | a response that carries a `CmsException` is answered by the error chain | `Cms::error_page()` |
| | the cookies `csrf` (a token was issued) and `locale` (a page set it, or a language switch) are appended | `Cms::respond()` |

The address of a request (`src/request_uri.rs`): the scheme is the first value of `X-Forwarded-Proto`, else the one of the URI, else `http`; the host is the first value of `X-Forwarded-Host`, else `Host`, else the one of the URI, without its port; the path is the one of `OriginalUri` when the router is nested. The proxy is always trusted: no option.

## Not ported

The files of the contents (`FileProvider`, `@blfs`, `@bltmp`, `FILESYSTEM_LOCAL_PATH`), the cache of the derived images and its static route (`cachePath`, `cacheUrl`): they wait for `blackcube-fileprovider`. `Dcore` is built by the application, which gives it its `FileUrls` when it has some (`DcoreConfiguration::with_file_urls()`).
