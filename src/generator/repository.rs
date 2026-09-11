//! Repository page generation: section index + item pages.

use crate::error::Error;
use crate::generator::{Generator, links_table, properties_table};
use crate::model::{ObjectRef, Repository};

/// Sort key for the repositories index: name (case-insensitive), then gramps ID.
fn sort_key(repo: &Repository) -> (String, String) {
    (repo.name.to_lowercase(), repo.gramps_id.to_lowercase())
}

/// Build the `[extra]` TOML table for one repository page.
fn repo_extra(g: &Generator, repo_index: usize, repo: &Repository) -> toml::Value {
    let obj_ref = ObjectRef::repository(repo_index);

    let mut props: Vec<(&str, String)> = Vec::new();

    if let Some(rtype) = &repo.repo_type
        && !rtype.is_empty()
    {
        props.push(("Type", rtype.clone()));
    }
    if let Some(addr) = &repo.address
        && !addr.is_empty()
    {
        props.push(("Address", addr.clone()));
    }
    if let Some(url) = &repo.url
        && !url.is_empty()
    {
        props.push(("URL", url.clone()));
    }

    let prop_pairs: Vec<(&str, &str)> = props
        .iter()
        .map(|(key, value)| (*key, value.as_str()))
        .collect();

    let mut extra = toml::map::Map::new();
    extra.insert(
        "gramps_id".into(),
        toml::Value::String(repo.gramps_id.clone()),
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

/// Generate `content/repositories/_index.md` (sorted link list) and one page
/// per repository.
pub fn generate(g: &Generator) -> Result<(), Error> {
    let mut sorted: Vec<(usize, &Repository)> = g.db.repositories.iter().enumerate().collect();
    sorted.sort_by(|a, b| sort_key(a.1).cmp(&sort_key(b.1)));

    let mut index_body = String::new();
    for (index, repo) in &sorted {
        let slug = g.slug(&repo.gramps_id);
        let title = repo.name.clone();
        let index_label = format!("{} ({})", repo.name, repo.gramps_id);
        index_body.push_str(&format!(
            "- [{label}](/repositories/{slug}/)\n",
            label = index_label
        ));
        let extra = repo_extra(g, *index, repo);
        let path = g
            .output_dir
            .join("content")
            .join("repositories")
            .join(format!("{slug}.md"));
        g.write_page(&path, &title, "repository.html", Some(extra), "")?;
    }

    let index_path = g
        .output_dir
        .join("content")
        .join("repositories")
        .join("_index.md");
    g.write_page(
        &index_path,
        "Repositories",
        "section.html",
        None,
        &index_body,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generator::Generator;
    use crate::model::{GrampsDatabase, Note, Repository};

    /// A small database with repositories, one linked to a note.
    fn sample_db() -> GrampsDatabase {
        let mut db = GrampsDatabase::new();

        db.notes.push(Note {
            handle: "n1".into(),
            gramps_id: "N0000".into(),
            note_type: "General".into(),
            text: "A repository note.".into(),
        });

        // Repo 0: complete record with all optional fields.
        db.repositories.push(Repository {
            handle: "r1".into(),
            gramps_id: "R0001".into(),
            name: "Whiskerton Historical Archive".into(),
            repo_type: Some("Archive".into()),
            address: Some("123 Main St".into()),
            url: Some("https://archive.example.com".into()),
            note_refs: vec!["n1".into()],
        });
        // Repo 1: minimal — only name, no optional fields.
        db.repositories.push(Repository {
            handle: "r2".into(),
            gramps_id: "R0000".into(),
            name: "County Library".into(),
            repo_type: None,
            address: None,
            url: None,
            note_refs: vec![],
        });

        db
    }

    fn frontmatter_of(g: &Generator, relative: &str) -> toml::Value {
        crate::generator::parse_frontmatter(&g.output_dir.join(relative)).unwrap()
    }

    #[test]
    fn repo_index_sorted_by_name_then_gramps_id() {
        let db = sample_db();
        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        let raw =
            std::fs::read_to_string(tmp.path().join("content/repositories/_index.md")).unwrap();
        let markdown = raw.split_once("\n+++\n").unwrap().1;
        let lines: Vec<&str> = markdown.lines().collect();

        // "County Library" sorts before "Whiskerton Historical Archive"
        assert!(
            lines[0].contains("County Library"),
            "first should be County Library, got: {}",
            lines[0]
        );
        assert!(
            lines[1].contains("Whiskerton Historical Archive"),
            "second should be Whiskerton Historical Archive, got: {}",
            lines[1]
        );
    }

    #[test]
    fn repo_page_has_expected_frontmatter() {
        let db = sample_db();
        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        let front = frontmatter_of(&g, "content/repositories/r0001.md");
        assert_eq!(
            front["title"].as_str(),
            Some("Whiskerton Historical Archive")
        );
        assert_eq!(front["template"].as_str(), Some("repository.html"));
        assert_eq!(front["extra"]["gramps_id"].as_str(), Some("R0001"));
        assert_eq!(
            front["extra"]["properties"]["Type"].as_str(),
            Some("Archive")
        );
        assert_eq!(
            front["extra"]["properties"]["Address"].as_str(),
            Some("123 Main St")
        );
        assert_eq!(
            front["extra"]["properties"]["URL"].as_str(),
            Some("https://archive.example.com")
        );

        // Outgoing links: note.
        let links = front["extra"]["links"].as_table().unwrap();
        let notes = links["notes"].as_array().unwrap();
        assert_eq!(
            notes[0]["label"].as_str(),
            Some("A repository note. (N0000)")
        );
    }

    #[test]
    fn repo_without_optional_fields_omits_properties() {
        let db = sample_db();
        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        let front = frontmatter_of(&g, "content/repositories/r0000.md");
        let props = front["extra"]["properties"].as_table().unwrap();
        assert!(props.is_empty(), "minimal repo has no optional properties");
    }
}
