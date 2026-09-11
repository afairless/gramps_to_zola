//! Source page generation: section index + item pages.

use crate::error::Error;
use crate::generator::{Generator, links_table, properties_table};
use crate::model::{ObjectRef, Source};

/// Sort key for the sources index: title (case-insensitive), then gramps ID.
fn sort_key(source: &Source) -> (String, String) {
    (source.title.to_lowercase(), source.gramps_id.to_lowercase())
}

/// Build the `[extra]` TOML table for one source page.
fn source_extra(g: &Generator, source_index: usize, source: &Source) -> toml::Value {
    let obj_ref = ObjectRef::source(source_index);

    let mut props: Vec<(&str, String)> = Vec::new();

    if let Some(author) = &source.author
        && !author.is_empty()
    {
        props.push(("Author", author.clone()));
    }
    if let Some(pub_info) = &source.publication_info
        && !pub_info.is_empty()
    {
        props.push(("Publication info", pub_info.clone()));
    }
    if let Some(abbrev) = &source.abbreviation
        && !abbrev.is_empty()
    {
        props.push(("Abbreviation", abbrev.clone()));
    }

    let prop_pairs: Vec<(&str, &str)> = props
        .iter()
        .map(|(key, value)| (*key, value.as_str()))
        .collect();

    let mut extra = toml::map::Map::new();
    extra.insert(
        "gramps_id".into(),
        toml::Value::String(source.gramps_id.clone()),
    );
    extra.insert("properties".into(), properties_table(&prop_pairs));
    extra.insert(
        "links".into(),
        links_table(g.db, g.idx, g.idx.forward_links(obj_ref)),
    );
    extra.insert(
        "referenced_by".into(),
        links_table(g.db, g.idx, g.idx.reverse_links(obj_ref)),
    );
    toml::Value::Table(extra)
}

/// Generate `content/sources/_index.md` (sorted link list) and one page per
/// source.
pub fn generate(g: &Generator) -> Result<(), Error> {
    let mut sorted: Vec<(usize, &Source)> = g.db.sources.iter().enumerate().collect();
    sorted.sort_by(|a, b| sort_key(a.1).cmp(&sort_key(b.1)));

    let mut index_body = String::new();
    for (index, source) in &sorted {
        let slug = g.slug(&source.gramps_id);
        let title = source.title.clone();
        let index_label = format!("{} ({})", source.title, source.gramps_id);
        index_body.push_str(&format!(
            "- [{label}](/sources/{slug}/)\n",
            label = index_label
        ));
        let extra = source_extra(g, *index, source);
        let path = g
            .output_dir
            .join("content")
            .join("sources")
            .join(format!("{slug}.md"));
        g.write_page(&path, &title, "source.html", Some(extra), "")?;
    }

    let index_path = g
        .output_dir
        .join("content")
        .join("sources")
        .join("_index.md");
    g.write_page(&index_path, "Sources", "section.html", None, &index_body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generator::Generator;
    use crate::model::{GrampsDatabase, Note, Repository, Source};

    /// A small database with sources, one linked to a repository and a note.
    fn sample_db() -> GrampsDatabase {
        let mut db = GrampsDatabase::new();

        db.notes.push(Note {
            handle: "n1".into(),
            gramps_id: "N0000".into(),
            note_type: "General".into(),
            text: "A source note.".into(),
        });
        db.repositories.push(Repository {
            handle: "r1".into(),
            gramps_id: "R0000".into(),
            name: "Whiskerton Archive".into(),
            repo_type: Some("Archive".into()),
            address: None,
            url: None,
            note_refs: vec![],
        });

        // Source 0: complete record with repository + note.
        db.sources.push(Source {
            handle: "s1".into(),
            gramps_id: "S0001".into(),
            title: "Meowser Family Bible".into(),
            author: Some("John Meowser".into()),
            publication_info: Some("Published privately, 1920".into()),
            abbreviation: Some("Bible".into()),
            repository: Some("r1".into()),
            note_refs: vec!["n1".into()],
            media_refs: vec![],
        });
        // Source 1: minimal record — only title, no optional fields.
        db.sources.push(Source {
            handle: "s2".into(),
            gramps_id: "S0000".into(),
            title: "Census".into(),
            author: None,
            publication_info: None,
            abbreviation: None,
            repository: None,
            note_refs: vec![],
            media_refs: vec![],
        });

        db
    }

    fn frontmatter_of(g: &Generator, relative: &str) -> toml::Value {
        crate::generator::parse_frontmatter(&g.output_dir.join(relative)).unwrap()
    }

    #[test]
    fn source_index_sorted_by_title_then_gramps_id() {
        let db = sample_db();
        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        let raw = std::fs::read_to_string(tmp.path().join("content/sources/_index.md")).unwrap();
        let markdown = raw.split_once("\n+++\n").unwrap().1;
        let lines: Vec<&str> = markdown.lines().collect();

        // "Census" sorts before "Meowser Family Bible" alphabetically.
        assert!(
            lines[0].contains("Census"),
            "first should be Census, got: {}",
            lines[0]
        );
        assert!(
            lines[1].contains("Meowser Family Bible"),
            "second should be Meowser Family Bible, got: {}",
            lines[1]
        );
    }

    #[test]
    fn source_page_has_expected_frontmatter() {
        let db = sample_db();
        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        let front = frontmatter_of(&g, "content/sources/s0001.md");
        assert_eq!(front["title"].as_str(), Some("Meowser Family Bible"));
        assert_eq!(front["template"].as_str(), Some("source.html"));
        assert_eq!(front["extra"]["gramps_id"].as_str(), Some("S0001"));
        assert_eq!(
            front["extra"]["properties"]["Author"].as_str(),
            Some("John Meowser")
        );
        assert_eq!(
            front["extra"]["properties"]["Publication info"].as_str(),
            Some("Published privately, 1920")
        );
        assert_eq!(
            front["extra"]["properties"]["Abbreviation"].as_str(),
            Some("Bible")
        );

        // Outgoing links: repository and note.
        let links = front["extra"]["links"].as_table().unwrap();
        let repositories = links["repositories"].as_array().unwrap();
        assert_eq!(
            repositories[0]["label"].as_str(),
            Some("Whiskerton Archive (R0000)")
        );
        assert_eq!(
            repositories[0]["url"].as_str(),
            Some("/repositories/r0000/")
        );
        let notes = links["notes"].as_array().unwrap();
        assert_eq!(notes[0]["label"].as_str(), Some("A source note. (N0000)"));
    }

    #[test]
    fn source_without_optional_fields_omits_properties() {
        let db = sample_db();
        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        let front = frontmatter_of(&g, "content/sources/s0000.md");
        let props = front["extra"]["properties"].as_table().unwrap();
        assert!(
            props.is_empty(),
            "minimal source has no optional properties"
        );
    }
}
