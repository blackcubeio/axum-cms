# axum-cms

The Blackcube CMS in an axum application, by one mount: a request routed to the handler of its page, the special
routes and the redirects, the error pages, the language and the CSRF token of the visitor, the settings read from the
environment. The application holds its own code only: its handlers, its templates. The port of
`@blackcube/nestjs-cms`, on `blackcube-ssr` and `blackcube-dcore`.

Documentation: [docs/](https://github.com/blackcubeio/axum-cms/blob/main/docs/index.md) for developers,
[llm-doc/](https://github.com/blackcubeio/axum-cms/blob/main/llm-doc/index.md) for LLMs — both shipped in the crate.

## Installation

```toml
[dependencies]
axum-cms = "1.0"
```

ICU is read through its C library (`rust_icu`): it must be installed with its development files. See
[docs/installation.md](docs/installation.md).

## Usage

```rust,no_run
use axum::Router;
use axum_cms::{Cms, CmsElement, CmsHandlers, CmsOptions, CmsSettings};
use blackcube_dcore::{Dcore, DcoreConfiguration};

/// The handler of the pages whose type names the route `page`.
async fn show(CmsElement(element): CmsElement) -> String {
    element.name().to_owned()
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let database = CmsSettings::default().connect().await?;
    let dcore = Dcore::new(DcoreConfiguration::new(database));
    let options = CmsOptions {
        excluded_prefixes: vec!["assets/".to_owned()],
        xeo: true,
        md_alternate: true,
        ..CmsOptions::default()
    };
    let cms = Cms::new(dcore, options, CmsHandlers::new().page("page", show));

    cms.register_types().await?;

    let application = cms.mount(Router::new());
    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000").await?;

    axum::serve(listener, application).await?;

    Ok(())
}
```

| | |
|---|---|
| [docs/installation.md](docs/installation.md) | Install, the mount, its options and its settings, what it does, the tests |
| [docs/handlers.md](docs/handlers.md) | Writing a handler, what it is given, the types, the error pages |
| [docs/request.md](docs/request.md) | The SEO data, the language, the CSRF token |

## Related packages

| Package | |
|---|---|
| [`blackcube/ssr`](https://packagist.org/packages/blackcube/ssr) ([GitHub](https://github.com/blackcubeio/ssr)) | the PHP original, with its Yii and Laravel bindings |
| [`@blackcube/nestjs-cms`](https://www.npmjs.com/package/@blackcube/nestjs-cms) ([GitHub](https://github.com/blackcubeio/nestjs-cms)) | the binding for NestJS |

## Tests

`cargo test`, with `DB_URL` in a `.env` file (see `.env.example`): real requests through an axum router, against what
the PHP answered. See [docs/installation.md](docs/installation.md).

## License

BSD-3-Clause, see [LICENSE.md](LICENSE.md).
