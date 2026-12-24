# Documentation — axum-cms

The Blackcube CMS in an axum application, by one mount: a request routed to the handler of its page, the special
routes and the redirects, the error pages, the language and the CSRF token of the visitor, the settings read from the
environment. The application holds its own code only: its handlers, its templates.

## What this crate gives you

```text
  GET /about ──► Cms
                   ├─ CSRF, language
                   ├─ the slug /about of the host → a Content of type "page"
                   ├─ its Xeo, its JSON-LD, its markdown version
                   └─ CmsHandlers::new().page("page", show)           a handler of the application
                         async fn show(CmsElement(element): CmsElement, …)

  robots.txt, sitemap.xml, llms.txt, *.md, redirects                  answered by the CMS
  a route nothing answers, an error, a panic                          → the error page of their status
```

## Contents

| File | Topic |
|---|---|
| [installation.md](installation.md) | Install, the mount, its options and its settings, what it does, the tests |
| [handlers.md](handlers.md) | Writing a handler, what it is given, the types, the error pages |
| [request.md](request.md) | The SEO data, the language, the CSRF token |

## When to use what

| You want to… | Use |
|---|---|
| Answer a type of page | `CmsHandlers::page(route, handler)` |
| Read the element of the page | the parameter `CmsElement` |
| Answer a 404 or a 500 with a page of the CMS | `CmsHandlers::error(route, statuses, handler)` |
| Answer an error the CMS has no page for | `CmsHandlers::default_error(handler)` |
| Fail in a handler | return a `CmsException`, or any error with `?` |
| Keep a path away from the CMS | `CmsOptions::excluded_prefixes` |
| Protect a form | the parameter `CsrfToken`; the check is mounted |

## Conventions

- **A handler is an axum handler**: a function that takes extractors and returns a response.
- **The settings bear the names of the PHP applications**: the two share one `.env`.
- **A request no handler answers goes on** to the routes of the application.

## Differences with the PHP and NestJS packages

- A handler is registered by its route when the application is built; the PHP scans files for an attribute, NestJS
  reads a decorator among its providers.
- What a route serves — contents, tags or both — is said when it is registered (`page()`, `content_page()`,
  `tag_page()`); the PHP and NestJS read it from the parameters of the handler.
- The element is given by an extractor, `CmsElement` for a content or a tag; NestJS has two decorators,
  `@CmsContentOrTag()` and `@CmsElement()`.
- The scope of dcore is a parameter (`CmsScope`); in NestJS it is ambient.
- An error is a value a handler returns (`CmsException`); in PHP and NestJS it is thrown.
- An error the CMS has no page for is answered by the error handler by default the application gave, else by its
  status alone; in PHP the framework answers its own page.
- The types are written when the application calls `Cms::register_types()`; NestJS writes them by itself at start,
  the PHP writes none.
- The language and the CSRF token are kept in cookies, as in NestJS; the PHP keeps them in its session.
- The files of the contents and the cache of the derived images are not ported yet.
