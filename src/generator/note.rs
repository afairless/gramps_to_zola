//! Note page generation: section index + item pages.

use crate::error::Error;
use crate::generator::label::{link_label, note_preview};
use crate::generator::{Generator, links_table, properties_table};
use crate::model::{Note, ObjectRef};

/// Sort key for the notes index: gramps ID (case-insensitive).
fn sort_key(note: &Note) -> String {
    note.gramps_id.to_lowercase()
}

/// Build the `[extra]` TOML table for one note page.
fn note_extra(g: &Generator, note_index: usize, note: &Note) -> toml::Value {
    let obj_ref = ObjectRef::note(note_index);

    let mut props: Vec<(&str, String)> = Vec::new();
    if !note.note_type.is_empty() {
        props.push(("Note type", note.note_type.clone()));
    }

    let prop_pairs: Vec<(&str, &str)> = props
        .iter()
        .map(|(key, value)| (*key, value.as_str()))
        .collect();

    let mut extra = toml::map::Map::new();
    extra.insert(
        "gramps_id".into(),
        toml::Value::String(note.gramps_id.clone()),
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

/// Generate `content/notes/_index.md` (sorted link list) and one page per
/// note. The note text is written as the page's Markdown body, rendered by
/// the template via `{{ page.content | safe }}`.
pub fn generate(g: &Generator) -> Result<(), Error> {
    let mut sorted: Vec<(usize, &Note)> = g.db.notes.iter().enumerate().collect();
    sorted.sort_by(|a, b| sort_key(a.1).cmp(&sort_key(b.1)));

    let mut index_body = String::new();
    for (index, note) in &sorted {
        let slug = g.slug(&note.gramps_id);
        let preview = note_preview(&note.text, 12);
        // Title: "{type}: {preview}", falling back to the type alone, then
        // the preview alone, then the bare ID (an empty note never renders
        // `N0000 (N0000)`; Step 6's template guard drops the chip for the
        // bare-ID fallback).
        let title = if !note.note_type.is_empty() && !preview.is_empty() {
            format!("{}: {}", note.note_type, preview)
        } else if !note.note_type.is_empty() {
            note.note_type.clone()
        } else if !preview.is_empty() {
            preview.clone()
        } else {
            note.gramps_id.clone()
        };
        let index_label = link_label(g.db, g.idx, ObjectRef::note(*index));
        index_body.push_str(&format!(
            "- [{label}](/notes/{slug}/)\n",
            label = index_label
        ));
        let extra = note_extra(g, *index, note);
        let path = g
            .output_dir
            .join("content")
            .join("notes")
            .join(format!("{slug}.md"));
        g.write_page(&path, &title, "note.html", Some(extra), &note.text)?;
    }

    let index_path = g.output_dir.join("content").join("notes").join("_index.md");
    g.write_page(&index_path, "Notes", "section.html", None, &index_body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generator::Generator;
    use crate::model::{GrampsDatabase, Note};

    /// A small database with notes; one is referenced by a person.
    fn sample_db() -> GrampsDatabase {
        let mut db = GrampsDatabase::new();

        db.notes.push(Note {
            handle: "n1".into(),
            gramps_id: "N0001".into(),
            note_type: "General".into(),
            text: "Biographical note about Harry.".into(),
        });
        db.notes.push(Note {
            handle: "n2".into(),
            gramps_id: "N0000".into(),
            note_type: "Research".into(),
            text: "TODO: verify census records.".into(),
        });

        db
    }

    fn frontmatter_of(g: &Generator, relative: &str) -> toml::Value {
        crate::generator::parse_frontmatter(&g.output_dir.join(relative)).unwrap()
    }

    #[test]
    fn note_index_sorted_by_gramps_id() {
        let db = sample_db();
        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        let raw = std::fs::read_to_string(tmp.path().join("content/notes/_index.md")).unwrap();
        let markdown = raw.split_once("\n+++\n").unwrap().1;
        let lines: Vec<&str> = markdown.lines().collect();

        // Index lines show the note preview plus the Gramps ID.
        assert_eq!(
            lines[0],
            "- [TODO: verify census records. (N0000)](/notes/n0000/)"
        );
        assert_eq!(
            lines[1],
            "- [Biographical note about Harry. (N0001)](/notes/n0001/)"
        );
    }

    #[test]
    fn note_index_preview_truncates_long_text() {
        // A 13-word note truncates to the first 12 words with an ellipsis
        // (U+2026) in both the index line and the page title; a 12-word note
        // renders verbatim without one.
        let mut db = GrampsDatabase::new();
        db.notes.push(Note {
            handle: "n1".into(),
            gramps_id: "N0000".into(),
            note_type: String::new(),
            text: "one two three four five six seven eight nine ten eleven twelve thirteen".into(),
        });

        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        let raw = std::fs::read_to_string(tmp.path().join("content/notes/_index.md")).unwrap();
        let markdown = raw.split_once("\n+++\n").unwrap().1;
        assert_eq!(
            markdown,
            "- [one two three four five six seven eight nine ten eleven twelve… (N0000)](/notes/n0000/)\n"
        );
    }

    #[test]
    fn note_page_title_uses_type_and_preview() {
        let db = sample_db();
        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        let front = frontmatter_of(&g, "content/notes/n0001.md");
        assert_eq!(
            front["title"].as_str(),
            Some("General: Biographical note about Harry.")
        );
        let front = frontmatter_of(&g, "content/notes/n0000.md");
        assert_eq!(
            front["title"].as_str(),
            Some("Research: TODO: verify census records.")
        );
    }

    #[test]
    fn note_title_falls_back_to_type_then_preview_then_id() {
        // Type only (no text), text only (no type), and neither → the bare ID.
        let mut db = GrampsDatabase::new();
        db.notes.push(Note {
            handle: "n1".into(),
            gramps_id: "N0000".into(),
            note_type: "General".into(),
            text: "   \n  ".into(),
        });
        db.notes.push(Note {
            handle: "n2".into(),
            gramps_id: "N0001".into(),
            note_type: String::new(),
            text: "Plain text note.".into(),
        });
        db.notes.push(Note {
            handle: "n3".into(),
            gramps_id: "N0002".into(),
            note_type: String::new(),
            text: "".into(),
        });

        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        assert_eq!(
            frontmatter_of(&g, "content/notes/n0000.md")["title"].as_str(),
            Some("General")
        );
        assert_eq!(
            frontmatter_of(&g, "content/notes/n0001.md")["title"].as_str(),
            Some("Plain text note.")
        );
        assert_eq!(
            frontmatter_of(&g, "content/notes/n0002.md")["title"].as_str(),
            Some("N0002")
        );
    }

    #[test]
    fn note_page_has_expected_frontmatter_and_body() {
        let db = sample_db();
        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        let path = tmp.path().join("content/notes/n0001.md");
        let front = frontmatter_of(&g, "content/notes/n0001.md");
        assert_eq!(
            front["title"].as_str(),
            Some("General: Biographical note about Harry.")
        );
        assert_eq!(front["template"].as_str(), Some("note.html"));
        assert_eq!(front["extra"]["gramps_id"].as_str(), Some("N0001"));
        assert_eq!(
            front["extra"]["properties"]["Note type"].as_str(),
            Some("General")
        );

        // The note text is the page body after the frontmatter delimiter.
        let raw = std::fs::read_to_string(&path).unwrap();
        let body = raw.split_once("\n+++\n").unwrap().1;
        assert_eq!(body, "Biographical note about Harry.");
    }

    #[test]
    fn note_with_empty_type_omits_property() {
        let mut db = GrampsDatabase::new();
        db.notes.push(Note {
            handle: "n1".into(),
            gramps_id: "N0000".into(),
            note_type: String::new(),
            text: "Untyped note.".into(),
        });

        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        let front = frontmatter_of(&g, "content/notes/n0000.md");
        let props = front["extra"]["properties"].as_table().unwrap();
        assert!(props.is_empty());
    }
}
