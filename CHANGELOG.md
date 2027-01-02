# Changelog

All notable changes to this project will be documented in this file.

## [Unreleased]

## [1.1.0] - 2027-01-01

- The page of a Content or of a Tag answers its markdown version on its own path when the `Accept` header of the
  request asks for `text/markdown` (listed, with a quality that is not zero and not below the one of `text/html`;
  `*/*` does not ask for it). The document is the one of `<path>.md`. A redirection answered by the handler of the
  page is returned as it is. The other answers of the page carry `Vary: Accept` (`docs/request.md`,
  `llm-doc/request.md`).
- A page whose type carries `noLanguage` leaves the language of the request as it is: the language of the element is
  not set on it and the `locale` cookie is not written (`docs/request.md`, `llm-doc/request.md`).
- Requires `blackcube-dcore` 1.1 and `blackcube-ssr` 2.0.

## [1.0.1] - 2026-12-31

- README: the PHP original has Yii, Slim and Laravel bindings.

## [1.0.0] - 2026-12-24

The port of `@blackcube/nestjs-cms` 1.0 for axum.

- `Cms`: the CMS mounted on a router by `mount()`, or as a middleware (`cms_routing`).
- `CmsHandlers`: the handlers of the application by route — `page()`, `content_page()`, `tag_page()`, `error()`,
  `default_error()`.
- The parameters of a handler: `CmsContent`, `CmsTag`, `CmsElement`, `CmsSlug`, `CmsXeo`, `CmsScope`, `CmsLocale`,
  `CmsUri`, `CsrfToken`, `CmsException`.
- `CmsException`: the error of a handler; any error is one with `?`, a handler that panics answers one.
- The special routes, the redirects, the SEO data, the language (cookie, `Accept-Language` read by ICU, language
  switch), the CSRF token.
- The error pages, as the PHP answers them: the page of the CMS, else the error handler by default of the
  application, else the status alone.
- `Cms::register_types()`: a type written at start-up for each route no type carries.
- `CmsSettings`: the settings read from the environment under the names of a PHP Blackcube application, and dcore
  built with them — the connection, the files of the contents, the cache of the derived files
  (`blackcube-fileprovider`). `Cms::from_settings()` mounts the CMS on them.
- The folder of the derived files served under its URL (`CmsOptions::cache_folder`).
- Documentation: `docs/` for developers, `llm-doc/` for LLMs, shipped in the crate; the examples of `docs/` are
  compiled by the tests.
