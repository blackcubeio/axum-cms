use std::sync::Arc;

use blackcube_ssr::SpecialPaths;
use serde_json::Value;

/// What an application does with the JSON-LD objects of a page before they are written: the objects to use.
pub type JsonLdTransformer = Arc<dyn Fn(Vec<Value>) -> Vec<Value> + Send + Sync>;

/// What the application tells the CMS about its pages. Everything has a default.
#[derive(Clone)]
pub struct CmsOptions {
    /// The paths the CMS leaves alone, without their leading slash (`assets/`, `api/`).
    pub excluded_prefixes: Vec<String>,
    /// `true`: the SEO data of a page are built and given to its handler (`CmsXeo`).
    pub xeo: bool,
    /// `true`: a page announces its markdown version, in its head and in a `Link` header.
    pub md_alternate: bool,
    /// The paths of the documents the site writes by itself; `None` for one: it is not served.
    pub special_paths: SpecialPaths,
    /// The language of a request that asks for none the site handles. It is not checked against the languages of
    /// the site.
    pub default_locale: Option<String>,
    /// `false`: the routing neither reads nor sets the language, `default_locale` included.
    pub locale: bool,
    /// The JSON-LD objects to use in place of the ones of the page.
    pub json_ld_transformer: Option<JsonLdTransformer>,
}

impl Default for CmsOptions {
    fn default() -> CmsOptions {
        CmsOptions {
            excluded_prefixes: Vec::new(),
            xeo: false,
            md_alternate: false,
            special_paths: SpecialPaths::default(),
            default_locale: None,
            locale: true,
            json_ld_transformer: None,
        }
    }
}
