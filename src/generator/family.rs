//! Family page generation: section index + item pages.

use crate::error::Error;
use crate::generator::label::{family_description, link_label};
use crate::generator::name::display_name;
use crate::generator::{Generator, links_table, properties_table};
use crate::index::ResolvedIndex;
use crate::model::{ChildRef, Family, GrampsDatabase, ObjectRef};

/// Sort key for the families index: gramps ID (case-insensitive).
fn sort_key(family: &Family) -> String {
    family.gramps_id.to_lowercase()
}

/// Resolve a handle to a gramps ID string if the handle exists in the index.
fn gramps_id_for_handle(db: &GrampsDatabase, idx: &ResolvedIndex, handle: &str) -> Option<String> {
    let obj_ref = idx.by_handle(handle)?;
    Some(db.gramps_id(obj_ref).to_string())
}

/// Resolve a handle to a display name for a person (shared
/// `name::display_name` — preferred name, falling back to the own Gramps
/// ID), or `""` when the handle dangles.
fn person_display_for_handle(db: &GrampsDatabase, idx: &ResolvedIndex, handle: &str) -> String {
    let obj_ref = match idx.by_handle(handle) {
        Some(r) => r,
        None => return String::new(),
    };
    display_name(&db.people[obj_ref.index]).to_string()
}

/// `"<Name> (<ID>)"` for a resolved person handle, dropping the `(<ID>)`
/// suffix when the display name equals the person's own Gramps ID (an
/// unnamed person renders the bare ID, never `I0002 (I0002)`); `""` when
/// the handle dangles (callers omit the property row).
fn person_label_for_handle(db: &GrampsDatabase, idx: &ResolvedIndex, handle: &str) -> String {
    let obj_ref = match idx.by_handle(handle) {
        Some(r) => r,
        None => return String::new(),
    };
    let id = db.gramps_id(obj_ref).to_string();
    let display = display_name(&db.people[obj_ref.index]).to_string();
    if display == id {
        id
    } else {
        format!("{display} ({id})")
    }
}

/// Combine a child's `father_rel` / `mother_rel` into one display string.
///
/// * both present **and equal** → render the single label once (e.g.
///   `"Adopted"` for an adopted/adopted child)
/// * both present and differing → `"father: X, mother: Y"`
/// * either missing → `None`, so the caller can omit `rel` from the row
fn child_rel_text(father_rel: &Option<String>, mother_rel: &Option<String>) -> Option<String> {
    match (father_rel.as_deref(), mother_rel.as_deref()) {
        (Some(father), Some(mother)) if father == mother => Some(father.to_string()),
        (Some(father), Some(mother)) => Some(format!("father: {father}, mother: {mother}")),
        _ => None,
    }
}

/// Build one `{ id, label, rel, url }` row for a resolved child reference.
/// Dangling (unresolvable) handles are skipped, mirroring the former
/// `Children` property filter.
fn child_row(g: &Generator, child_ref: &ChildRef) -> Option<toml::Value> {
    let id = gramps_id_for_handle(g.db, g.idx, &child_ref.handle)?;
    let mut row = toml::map::Map::new();
    row.insert("id".into(), toml::Value::String(id.clone()));
    row.insert(
        "label".into(),
        toml::Value::String(person_display_for_handle(g.db, g.idx, &child_ref.handle)),
    );
    if let Some(rel) = child_rel_text(&child_ref.father_rel, &child_ref.mother_rel) {
        row.insert("rel".into(), toml::Value::String(rel));
    }
    row.insert(
        "url".into(),
        toml::Value::String(format!("/people/{}/", g.slug(&id))),
    );
    Some(toml::Value::Table(row))
}

/// Build the `[extra]` TOML table for one family page.
fn family_extra(g: &Generator, family_index: usize, family: &Family) -> toml::Value {
    let obj_ref = ObjectRef::family(family_index);

    let mut props: Vec<(&str, String)> = Vec::new();
    props.push(("Rel type", family.rel_type.clone()));

    if let Some(father_handle) = &family.father {
        let label = person_label_for_handle(g.db, g.idx, father_handle);
        if !label.is_empty() {
            props.push(("Father", label));
        }
    }
    if let Some(mother_handle) = &family.mother {
        let label = person_label_for_handle(g.db, g.idx, mother_handle);
        if !label.is_empty() {
            props.push(("Mother", label));
        }
    }
    let prop_pairs: Vec<(&str, &str)> = props
        .iter()
        .map(|(key, value)| (*key, value.as_str()))
        .collect();

    let mut extra = toml::map::Map::new();
    extra.insert(
        "gramps_id".into(),
        toml::Value::String(family.gramps_id.clone()),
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
    let children: Vec<toml::Value> = family
        .child_refs
        .iter()
        .filter_map(|child_ref| child_row(g, child_ref))
        .collect();
    if !children.is_empty() {
        extra.insert("children".into(), toml::Value::Array(children));
    }
    toml::Value::Table(extra)
}

/// Generate `content/families/_index.md` (sorted link list) and one page
/// per family.
pub fn generate(g: &Generator) -> Result<(), Error> {
    let mut sorted: Vec<(usize, &Family)> = g.db.families.iter().enumerate().collect();
    sorted.sort_by(|a, b| sort_key(a.1).cmp(&sort_key(b.1)));

    let mut index_body = String::new();
    for (index, family) in &sorted {
        let slug = g.slug(&family.gramps_id);
        let index_label = link_label(g.db, g.idx, ObjectRef::family(*index));
        index_body.push_str(&format!(
            "- [{label}](/families/{slug}/)\n",
            label = index_label
        ));
        // Title: the family description (both parents, else one parent,
        // else first child), falling back to the bare Gramps ID when no
        // member is named — Step 6's template guard drops the redundant
        // chip in that case.
        let description = family_description(g.db, g.idx, family);
        let title = if description.is_empty() {
            family.gramps_id.clone()
        } else {
            description
        };
        let extra = family_extra(g, *index, family);
        let path = g
            .output_dir
            .join("content")
            .join("families")
            .join(format!("{slug}.md"));
        g.write_page(&path, &title, "family.html", Some(extra), "")?;
    }

    let index_path = g
        .output_dir
        .join("content")
        .join("families")
        .join("_index.md");
    g.write_page(&index_path, "Families", "section.html", None, &index_body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generator::Generator;
    use crate::model::{ChildRef, Family, Gender, GrampsDatabase, Name, Person};

    /// A small database with two families and connected people.
    fn sample_db() -> GrampsDatabase {
        let mut db = GrampsDatabase::new();

        db.people.push(Person {
            handle: "p1".into(),
            gramps_id: "I0001".into(),
            gender: Gender::Female,
            names: vec![Name {
                name_type: Some("Birth Name".into()),
                first_name: Some("Molly".into()),
                surname: Some("Smith".into()),
                call_name: None,
                suffix: None,
                title: None,
                display_name: "Molly Smith".into(),
            }],
            event_refs: vec![],
            child_of: vec![],
            parent_in: vec!["f2".into()],
            note_refs: vec![],
            media_refs: vec![],
        });
        db.people.push(Person {
            handle: "p2".into(),
            gramps_id: "I0002".into(),
            gender: Gender::Male,
            names: vec![Name {
                name_type: Some("Birth Name".into()),
                first_name: Some("Harry".into()),
                surname: Some("Meowser".into()),
                call_name: None,
                suffix: None,
                title: None,
                display_name: "Harry Meowser".into(),
            }],
            event_refs: vec![],
            child_of: vec!["f1".into()],
            parent_in: vec![],
            note_refs: vec![],
            media_refs: vec![],
        });
        db.people.push(Person {
            handle: "p3".into(),
            gramps_id: "I0003".into(),
            gender: Gender::Female,
            names: vec![Name {
                name_type: Some("Birth Name".into()),
                first_name: Some("Jane".into()),
                surname: Some("Meowser".into()),
                call_name: None,
                suffix: None,
                title: None,
                display_name: "Jane Meowser".into(),
            }],
            event_refs: vec![],
            child_of: vec![],
            parent_in: vec!["f1".into()],
            note_refs: vec![],
            media_refs: vec![],
        });
        db.people.push(Person {
            handle: "p4".into(),
            gramps_id: "I0004".into(),
            gender: Gender::Male,
            names: vec![],
            event_refs: vec![],
            child_of: vec![],
            parent_in: vec![],
            note_refs: vec![],
            media_refs: vec![],
        });

        // Family 1: Harry + Jane (married), child Molly
        db.families.push(Family {
            handle: "f1".into(),
            gramps_id: "F0001".into(),
            rel_type: "Married".into(),
            father: Some("p2".into()),
            mother: Some("p3".into()),
            child_refs: vec![ChildRef {
                handle: "p1".into(),
                father_rel: None,
                mother_rel: None,
            }],
            event_refs: vec![],
            note_refs: vec![],
            media_refs: vec![],
        });
        // Family 2: no father, no children (for edge case testing)
        db.families.push(Family {
            handle: "f2".into(),
            gramps_id: "F0000".into(),
            rel_type: "Unknown".into(),
            father: None,
            mother: Some("p4".into()),
            child_refs: vec![],
            event_refs: vec![],
            note_refs: vec![],
            media_refs: vec![],
        });

        db
    }

    fn frontmatter_of(g: &Generator, relative: &str) -> toml::Value {
        crate::generator::parse_frontmatter(&g.output_dir.join(relative)).unwrap()
    }

    #[test]
    fn family_index_sorted_by_gramps_id() {
        let db = sample_db();
        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        let raw = std::fs::read_to_string(tmp.path().join("content/families/_index.md")).unwrap();
        let markdown = raw.split_once("\n+++\n").unwrap().1;
        let lines: Vec<&str> = markdown.lines().collect();

        // F0000 (unnamed mother only) renders the bare ID — never
        // `- [(F0000)]` — and sorts before F0001 by gramps_id.
        assert_eq!(lines[0], "- [F0000](/families/f0000/)");
        assert_eq!(
            lines[1],
            "- [Harry Meowser & Jane Meowser (F0001)](/families/f0001/)"
        );
    }

    #[test]
    fn family_page_has_expected_frontmatter() {
        let db = sample_db();
        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        let front = frontmatter_of(&g, "content/families/f0001.md");
        assert_eq!(
            front["title"].as_str(),
            Some("Harry Meowser & Jane Meowser")
        );
        assert_eq!(front["template"].as_str(), Some("family.html"));
        assert_eq!(front["extra"]["gramps_id"].as_str(), Some("F0001"));
        assert_eq!(
            front["extra"]["properties"]["Rel type"].as_str(),
            Some("Married")
        );
        // Father/Mother properties carry the shared display name plus the
        // Gramps ID (`<Name> (<ID>)`).
        assert_eq!(
            front["extra"]["properties"]["Father"].as_str(),
            Some("Harry Meowser (I0002)")
        );
        assert_eq!(
            front["extra"]["properties"]["Mother"].as_str(),
            Some("Jane Meowser (I0003)")
        );
        // Children are surfaced as `extra.children` rows, not a bare-ID
        // `Children` property. Molly has no father/mother relation labels,
        // so her row omits `rel`.
        let props = front["extra"]["properties"].as_table().unwrap();
        assert!(!props.contains_key("Children"));
        let children = front["extra"]["children"].as_array().unwrap();
        assert_eq!(children.len(), 1);
        assert_eq!(children[0]["id"].as_str(), Some("I0001"));
        assert_eq!(children[0]["label"].as_str(), Some("Molly Smith"));
        assert_eq!(children[0]["url"].as_str(), Some("/people/i0001/"));
        assert!(
            children[0].get("rel").is_none(),
            "child with no father/mother relations must omit rel"
        );

        // Outgoing links: father, mother, child
        let links = front["extra"]["links"].as_table().unwrap();
        let people = links["people"].as_array().unwrap();
        assert_eq!(people.len(), 3);
        let labels: Vec<&str> = people
            .iter()
            .map(|v| v["label"].as_str().unwrap())
            .collect();
        assert!(labels.contains(&"Harry Meowser (I0002)"));
        assert!(labels.contains(&"Jane Meowser (I0003)"));
        assert!(labels.contains(&"Molly Smith (I0001)"));

        // Incoming links: Harry (child_of) and Jane (parent_in) reference this family
        let referenced_by = front["extra"]["referenced_by"].as_table().unwrap();
        let people = referenced_by["people"].as_array().unwrap();
        assert_eq!(people.len(), 2);
    }

    #[test]
    fn family_with_unnamed_members_falls_back_to_bare_id() {
        // F0000's only connection is an unnamed mother (display == own ID):
        // the title and index line fall back to the bare ID, and the Mother
        // property drops the `(<ID>)` suffix — never `I0004 (I0004)`.
        let db = sample_db();
        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        let front = frontmatter_of(&g, "content/families/f0000.md");
        assert_eq!(front["title"].as_str(), Some("F0000"));
        let props = front["extra"]["properties"].as_table().unwrap();
        assert_eq!(props["Mother"].as_str(), Some("I0004"));
        assert!(
            !props.contains_key("Father"),
            "father is absent; the property row must be omitted"
        );
        assert!(!props.contains_key("Children"));
    }

    /// A single-family database whose only child carries the given
    /// relationship labels.
    fn db_with_child_relations(
        father_rel: Option<&str>,
        mother_rel: Option<&str>,
    ) -> GrampsDatabase {
        let mut db = GrampsDatabase::new();
        db.people.push(Person {
            handle: "p1".into(),
            gramps_id: "I0001".into(),
            gender: Gender::Male,
            names: vec![Name {
                name_type: Some("Birth Name".into()),
                first_name: Some("Harry".into()),
                surname: Some("Meowser".into()),
                call_name: None,
                suffix: None,
                title: None,
                display_name: "Harry Meowser".into(),
            }],
            event_refs: vec![],
            child_of: vec![],
            parent_in: vec![],
            note_refs: vec![],
            media_refs: vec![],
        });
        db.families.push(Family {
            handle: "f1".into(),
            gramps_id: "F0001".into(),
            rel_type: "Married".into(),
            father: None,
            mother: None,
            child_refs: vec![ChildRef {
                handle: "p1".into(),
                father_rel: father_rel.map(str::to_string),
                mother_rel: mother_rel.map(str::to_string),
            }],
            event_refs: vec![],
            note_refs: vec![],
            media_refs: vec![],
        });
        db
    }

    /// Generate a single-family db and read the F0001 page frontmatter.
    fn frontmatter_for_child_relations(
        father_rel: Option<&str>,
        mother_rel: Option<&str>,
    ) -> toml::Value {
        let db = db_with_child_relations(father_rel, mother_rel);
        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());
        generate(&g).unwrap();
        frontmatter_of(&g, "content/families/f0001.md")
    }

    #[test]
    fn family_page_lists_children_with_relations() {
        let front = frontmatter_for_child_relations(Some("Birth"), Some("Birth"));
        let children = front["extra"]["children"].as_array().unwrap();
        assert_eq!(children.len(), 1);
        assert_eq!(children[0]["id"].as_str(), Some("I0001"));
        assert_eq!(children[0]["label"].as_str(), Some("Harry Meowser"));
        assert_eq!(children[0]["url"].as_str(), Some("/people/i0001/"));
        // Equal father/mother relations render the single label once.
        assert_eq!(children[0]["rel"].as_str(), Some("Birth"));
    }

    #[test]
    fn family_children_with_equal_relations_render_single_label() {
        // Both "Adopted" → one "Adopted".
        let front = frontmatter_for_child_relations(Some("Adopted"), Some("Adopted"));
        let children = front["extra"]["children"].as_array().unwrap();
        assert_eq!(children[0]["rel"].as_str(), Some("Adopted"));
    }

    #[test]
    fn family_children_with_differing_relations_join_both() {
        // fatherrel="Birth", motherrel="Adopted" → combined text.
        let front = frontmatter_for_child_relations(Some("Birth"), Some("Adopted"));
        let children = front["extra"]["children"].as_array().unwrap();
        assert_eq!(
            children[0]["rel"].as_str(),
            Some("father: Birth, mother: Adopted")
        );
    }

    #[test]
    fn family_children_without_relations_omit_rel() {
        let front = frontmatter_for_child_relations(None, None);
        let children = front["extra"]["children"].as_array().unwrap();
        assert_eq!(children.len(), 1);
        assert!(
            children[0].get("rel").is_none(),
            "child with no relation labels must omit rel"
        );
    }

    #[test]
    fn family_without_parents_or_children_omits_properties() {
        let mut db = sample_db();
        // Remove all people so F0000 has no resolvable parents.
        db.people.clear();
        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        let front = frontmatter_of(&g, "content/families/f0000.md");
        let props = front["extra"]["properties"].as_table().unwrap();
        assert_eq!(props["Rel type"].as_str(), Some("Unknown"));
        assert!(!props.contains_key("Father"));
        assert!(!props.contains_key("Mother"));
        assert!(!props.contains_key("Children"));
    }
}
