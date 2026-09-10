//! Home page generation (`content/_index.md`).

use crate::error::Error;
use crate::generator::Generator;
use crate::model::ParseMetadata;

/// Write the home page: a Markdown list of the 8 section indexes with
/// object counts, rendered by `index.html`.
pub fn generate(g: &Generator, metadata: &ParseMetadata) -> Result<(), Error> {
    let categories: [(&str, &str, usize); 8] = [
        ("people", "People", metadata.counts.people),
        ("families", "Families", metadata.counts.families),
        ("events", "Events", metadata.counts.events),
        ("places", "Places", metadata.counts.places),
        ("sources", "Sources", metadata.counts.sources),
        ("media", "Media", metadata.counts.media),
        ("repositories", "Repositories", metadata.counts.repositories),
        ("notes", "Notes", metadata.counts.notes),
    ];

    let mut body = String::from("## Indexes\n\n");
    for (path, label, count) in categories {
        body.push_str(&format!("- [{label}](/{path}/) — {count}\n"));
    }
    // The site-wide timeline lists every event chronologically, so it gets
    // the same link-line style with the event count.
    body.push_str(&format!(
        "- [Timeline](/timeline/) — {}\n",
        metadata.counts.events
    ));

    let path = g.output_dir.join("content").join("_index.md");
    g.write_page(&path, "Home", "index.html", None, &body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ObjectCounts;

    fn sample_metadata() -> ParseMetadata {
        ParseMetadata {
            source_path: "family.gramps".into(),
            parsed_at: chrono::DateTime::parse_from_rfc3339("2025-01-01T12:00:00Z")
                .unwrap()
                .with_timezone(&chrono::Utc),
            gramps_xml_version: Some("1.7.1".into()),
            counts: ObjectCounts {
                people: 2,
                families: 1,
                events: 3,
                places: 0,
                sources: 0,
                media: 0,
                repositories: 0,
                notes: 4,
            },
        }
    }

    #[test]
    fn home_page_lists_all_indexes_with_counts() {
        let db = crate::model::GrampsDatabase::new();
        let idx = crate::index::build_index(&db).0;
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g, &sample_metadata()).unwrap();

        let path = tmp.path().join("content").join("_index.md");
        let body = std::fs::read_to_string(&path).unwrap();
        assert!(body.contains("- [People](/people/) — 2"));
        assert!(body.contains("- [Families](/families/) — 1"));
        assert!(body.contains("- [Notes](/notes/) — 4"));

        let front = crate::generator::parse_frontmatter(&path).unwrap();
        assert_eq!(front["title"].as_str(), Some("Home"));
        assert_eq!(front["template"].as_str(), Some("index.html"));
    }

    #[test]
    fn home_page_links_timeline() {
        let db = crate::model::GrampsDatabase::new();
        let idx = crate::index::build_index(&db).0;
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g, &sample_metadata()).unwrap();

        let path = tmp.path().join("content").join("_index.md");
        let body = std::fs::read_to_string(&path).unwrap();
        assert!(
            body.contains("- [Timeline](/timeline/) — 3"),
            "timeline link line missing from home body: {body}"
        );
    }
}
