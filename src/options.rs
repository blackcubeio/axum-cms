use std::sync::Arc;

use blackcube_ssr::SpecialPaths;
use serde_json::Value;

/// What an application does with the JSON-LD objects of a page before they are written: the objects to use.
pub type JsonLdTransformer = Arc<dyn Fn(Vec<Value>) -> Vec<Value> + Send + Sync>;

/// The folder the derived files are written in — the scaled images, the thumbnails —, and the URL it is served under.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CmsCacheFolder {
    pub path: String,
    /// A path of the site (`/cache`). Another URL — the one of another server — is not served by the CMS.
    pub url: String,
}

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
    /// The folder of the derived files: the CMS serves it under its URL and leaves the paths under that URL alone.
    /// `None`: the application serves it, or another server does.
    pub cache_folder: Option<CmsCacheFolder>,
}

impl CmsOptions {
    /// The paths the CMS leaves alone: the ones the application names, and the ones under the URL of the folder of the
    /// derived files.
    pub(crate) fn left_prefixes(&self) -> Vec<String> {
        let mut prefixes = self.excluded_prefixes.clone();
        let cache_prefix = self
            .cache_folder
            .as_ref()
            .map(|cache_folder| format!("{}/", cache_folder.url.trim_matches('/')));

        if let Some(cache_prefix) = cache_prefix
            && prefixes.contains(&cache_prefix) == false
        {
            prefixes.push(cache_prefix);
        }

        prefixes
    }

    /// Where the folder of the derived files is mounted on the router: its URL when it is a path of the site.
    pub(crate) fn cache_route(&self) -> Option<(String, &str)> {
        let cache_folder = self.cache_folder.as_ref()?;
        let path = cache_folder.url.trim_matches('/');
        let is_served = cache_folder.url.starts_with('/') && path.is_empty() == false;

        is_served.then(|| (format!("/{path}"), cache_folder.path.as_str()))
    }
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
            cache_folder: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{CmsCacheFolder, CmsOptions};

    fn options(url: &str, excluded_prefixes: &[&str]) -> CmsOptions {
        CmsOptions {
            excluded_prefixes: excluded_prefixes.iter().map(|prefix| (*prefix).to_owned()).collect(),
            cache_folder: Some(CmsCacheFolder {
                path: "/var/app/public/cache".to_owned(),
                url: url.to_owned(),
            }),
            ..CmsOptions::default()
        }
    }

    /// What `getSsrOptions()` of `@blackcube/nestjs-cms` was measured to give.
    #[test]
    fn leaves_the_paths_of_the_derived_files_alone() {
        assert_eq!(options("/media/", &["assets/"]).left_prefixes(), ["assets/", "media/"]);
        assert_eq!(options("/cache", &[]).left_prefixes(), ["cache/"]);
        assert_eq!(options("/cache", &["cache/"]).left_prefixes(), ["cache/"]);
        assert_eq!(CmsOptions::default().left_prefixes(), Vec::<String>::new());
    }

    #[test]
    fn serves_the_derived_files_under_a_path_of_the_site() {
        let route = |url: &str| options(url, &[]).cache_route().map(|(route, _)| route);

        assert_eq!(route("/cache"), Some("/cache".to_owned()));
        assert_eq!(route("/media/cache/"), Some("/media/cache".to_owned()));
        assert_eq!(route("https://cdn.example.org/cache"), None);
        assert_eq!(route("/"), None);
        assert_eq!(CmsOptions::default().cache_route(), None);
    }
}
