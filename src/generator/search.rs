//! Search page generation (`content/search.md`).
//!
//! Zola's built-in search index (`build_search_index = true` in
//! `zola.toml`) emits `search-index.json` at build time; this page is the
//! client-side front end for it, rendered by `search.html` (a text input
//! plus the standard index-fetching JavaScript). The page is marked
//! `searchable = false` so it never matches itself and pollutes its own
//! results.

use crate::error::Error;
use crate::generator::Generator;

/// Generate `content/search.md`: `template = "search.html"`, title
/// `"Search"`, an empty body, and `searchable = false` in the frontmatter.
pub fn generate(g: &Generator) -> Result<(), Error> {
    let path = g.output_dir.join("content").join("search.md");
    g.write_page_with_frontmatter(
        &path,
        "Search",
        "search.html",
        None,
        &[("searchable", toml::Value::Boolean(false))],
        "",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generator::Generator;

    #[test]
    fn search_page_has_expected_frontmatter() {
        let db = crate::model::GrampsDatabase::new();
        let idx = crate::index::build_index(&db).0;
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        let path = tmp.path().join("content").join("search.md");
        let front = crate::generator::parse_frontmatter(&path).unwrap();
        assert_eq!(front["title"].as_str(), Some("Search"));
        assert_eq!(front["template"].as_str(), Some("search.html"));
        assert_eq!(front["searchable"].as_bool(), Some(false));

        // The body is empty: the search UI lives entirely in the template.
        let raw = std::fs::read_to_string(&path).unwrap();
        let body = raw.split_once("\n+++\n").unwrap().1;
        assert_eq!(body, "", "search page body must be empty");
    }
}
