# axum-cms — The mount

## `Cms` (`src/cms.rs`)

| Member | Behaviour |
|---|---|
| `Cms::new(dcore: Dcore, options: CmsOptions, handlers: CmsHandlers<()>) -> Cms` | built once; `Clone` (an `Arc`). Builds the `SsrRouting` of `blackcube-ssr` with `excluded_prefixes` — plus `<url of the cache folder without its slashes>/` — and `special_paths`, and the registry of the handlers |
| `Cms::from_settings(settings: &CmsSettings, options, handlers).await -> Result<Cms, CmsSettingsError>` | `Cms::new(settings.dcore().await?, settings.options(options), handlers)`: dcore with its connection, its two filesystems and its cache of files, and the folder of the derived files served |
| `cms.mount(router: Router) -> Router` | with a `cache_folder` whose URL is a path of the site, `router.nest_service(url, ServeDir)` first; then `router.fallback(404)`, then `CatchPanicLayer` of `tower-http`, then the middleware `cms_routing` outermost |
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
| `cache_folder: Option<CmsCacheFolder>` | `None` | `CmsCacheFolder { path, url }`: the folder of the derived files, served under its URL, the paths under that URL left alone |

## `CmsSettings` (`src/settings.rs`)

Public fields, all `Option<String>`, `Default`. A field that is `None` is read from the environment of the process.

| Field | Without it | Method |
|---|---|---|
| `database_url` | `mysql://<DB_USER>:<DB_PASSWORD>@<DB_HOST>:<DB_PORT>/<DB_DATABASE>`, login and password percent-encoded as `encodeURIComponent` does; `DB_PASSWORD` defaults to empty, `DB_HOST` to `127.0.0.1`, `DB_PORT` to `3306` | `database_url() -> Result<String, CmsSettingsError>` |
| `table_prefix` | `DB_TABLE_PREFIX`, else `""` | `table_prefix() -> String` |
| `timezone` | `APP_TIMEZONE`; absent or empty, nothing is set: the zone of the server is kept. The zone of the MySQL session, so of `NOW()`, which the publication dates are compared with | `timezone() -> Option<String>` |
| `filesystem_path` | `FILESYSTEM_LOCAL_PATH` — the folder of `@blfs` | `filesystem_path() -> Result<String, CmsSettingsError>` |
| `temporary_path` | `<started from>/runtime/tmp` — the folder of `@bltmp` | `temporary_path() -> String` |
| `cache_path` | `<started from>/public/cache` — the folder of the derived files | `cache_path() -> String` |
| `cache_url` | `/cache` | `cache_url() -> String` |

- `connect().await -> Result<DatabaseConnection, CmsSettingsError>`: opens the sea-orm connection with the address and the time zone, and gives dcore the prefix (`set_table_prefix`).
- `file_provider() -> Result<FileProvider, CmsSettingsError>`: two local filesystems of `blackcube-fileprovider`, `@blfs` (the default alias) and `@bltmp`; a folder that is not there is made.
- `cache_file(&file_provider) -> CacheFile`: `{ file_provider, cache_path, cache_url }`.
- `dcore().await -> Result<Dcore, CmsSettingsError>`: `DcoreConfiguration::new(connect().await?).with_file_provider(…).with_cache_file(…)`.
- `options(options: CmsOptions) -> CmsOptions`: the options with `cache_folder` = `{ cache_path(), cache_url() }`.
- `CmsSettingsError::Missing("DB_USER")` / `Missing("DB_DATABASE")` / `Missing("FILESYSTEM_LOCAL_PATH")`: `The environment does not name DB_USER`. `TablePrefix`: `Another table prefix was already given to this process` — a process works on one prefix. `Database(DbErr)`. `Files(FileProviderError)`: a folder that cannot be made.
- `CmsSettings::is_enabled(name) -> bool`: `true` when the variable is `true`, `1` or `yes`, in any case; a variable the environment does not name is off. `CmsSettings::is_debug()` is `is_enabled("APP_DEBUG")`.
- The crate loads no `.env`: the application does it (`dotenvy::dotenv()`) before `Cms::from_settings()`.

Percent-encoding measured against `encodeURIComponent` of Node, 2026-12-24: login `cms user`, password `p@ss:w/rd!*'()~é` → `mysql://cms%20user:p%40ss%3Aw%2Frd!*'()~%C3%A9@127.0.0.1:3306/blackcube`.

## What happens, and when

| When | What | Source |
|---|---|---|
| start | `Cms::from_settings()` (or `Cms::new()` with a `Dcore` of the application), `register_types()`, `mount()` — all called by the application | |
| each request | the scope of dcore is opened (`dcore.scope(None)`), the address is read, the CSRF token of the visitor is read from its cookie | `Cms::respond()` |
| | the CSRF token is checked, the language is read, the route is resolved, the handler answers or the request goes on | `Cms::answer()` |
| | a response that carries a `CmsException` is answered by the error chain | `Cms::error_page()` |
| | the cookies `csrf` (a token was issued) and `locale` (a page set it, or a language switch) are appended | `Cms::respond()` |

The address of a request (`src/request_uri.rs`): the scheme is the first value of `X-Forwarded-Proto`, else the one of the URI, else `http`; the host is the first value of `X-Forwarded-Host`, else `Host`, else the one of the URI, without its port; the path is the one of `OriginalUri` when the router is nested. The proxy is always trusted: no option.

## The derived files

- `CacheFile` of `blackcube-fileprovider` writes a derived file once in `cache_path` — an image scaled, covered, converted, a thumbnail — and gives its URL under `cache_url` (`/cache/seo/hero-c000ed.png`, the name the PHP gives it). dcore asks it for the images of the JSON-LD and of the markdown; a template asks it through `scope.dcore().cache_file()?.from(path)…get_url().await?`.
- With `cache_folder`, `mount()` serves the folder: `ServeDir` of `tower-http`, no index for a folder, nested at the URL when it is a path of the site (`/cache`, `/media/cache/`). A URL of another server (`https://cdn…`) and `/` are not served by the CMS.
- The paths under the URL are left alone by the routing of the pages: `<url without its slashes>/` is added to the excluded prefixes. Measured on `@blackcube/nestjs-cms`: `/media/` with `assets/` excluded → `assets/`, `media/`; no option → `cache/`.
- A file that is not there, a folder, a path that climbs out of the folder, and a method other than `GET` and `HEAD`: a `CmsException` 404, answered by the error chain. The CSRF token is checked there as anywhere.
- Case of `tests/routing.rs`: the home page of the measured site writes `seo/hero-c000ed.png`; `GET /cache/seo/hero-c000ed.png` answers its bytes as `image/png`, without a cookie.
