//! Family page generation: section index + item pages.

use crate::error::Error;
use crate::generator::{Generator, links_table, properties_table};
use crate::index::ResolvedIndex;
use crate::model::{Family, GrampsDatabase, ObjectRef};

/// Sort key for the families index: gramps ID (case-insensitive).
fn sort_key(family: &Family) -> String {
    family.gramps_id.to_lowercase()
}

/// Resolve a handle to a gramps ID string if the handle exists in the index.
fn gramps_id_for_handle(db: &GrampsDatabase, idx: &ResolvedIndex, handle: &str) -> Option<String> {
    let obj_ref = idx.by_handle(handle)?;
    Some(db.gramps_id(obj_ref).to_string())
}

/// Resolve a handle to a display name for a person (falling back to gramps ID).
fn person_display_for_handle(db: &GrampsDatabase, idx: &ResolvedIndex, handle: &str) -> String {
    let obj_ref = match idx.by_handle(handle) {
        Some(r) => r,
        None => return String::new(),
    };
    let person = &db.people[obj_ref.index];
    person
        .names
        .first()
        .map(|n| n.display_name.as_str())
        .unwrap_or(&person.gramps_id)
        .to_string()
}

/// Build the `[extra]` TOML table for one family page.
fn family_extra(g: &Generator, family_index: usize, family: &Family) -> toml::Value {
    let obj_ref = ObjectRef::family(family_index);

    let mut props: Vec<(&str, String)> = Vec::new();
    props.push(("Rel type", family.rel_type.clone()));

    if let Some(father_handle) = &family.father {
        let id = gramps_id_for_handle(g.db, g.idx, father_handle).unwrap_or_default();
        if !id.is_empty() {
            props.push(("Father", id));
        }
    }
    if let Some(mother_handle) = &family.mother {
        let id = gramps_id_for_handle(g.db, g.idx, mother_handle).unwrap_or_default();
        if !id.is_empty() {
            props.push(("Mother", id));
        }
    }
    if !family.child_refs.is_empty() {
        let children: Vec<String> = family
            .child_refs
            .iter()
            .filter_map(|cr| gramps_id_for_handle(g.db, g.idx, &cr.handle))
            .collect();
        if !children.is_empty() {
            props.push(("Children", children.join(", ")));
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
        links_table(g.db, g.idx.forward_links(obj_ref)),
    );
    extra.insert(
        "referenced_by".into(),
        links_table(g.db, g.idx.reverse_links(obj_ref)),
    );
    toml::Value::Table(extra)
}

/// Build a display name for the index line: use first name + " " + surname
/// from the first parent or child that has a name.
///
/// If no named person is connected, fall back to the gramps_id.
fn family_display_name(g: &Generator, family: &Family) -> String {
    // Try father first, then mother, then first child.
    if let Some(father_handle) = &family.father {
        let name = person_display_for_handle(g.db, g.idx, father_handle);
        if !name.is_empty() {
            return name;
        }
    }
    if let Some(mother_handle) = &family.mother {
        let name = person_display_for_handle(g.db, g.idx, mother_handle);
        if !name.is_empty() {
            return name;
        }
    }
    if let Some(child) = family.child_refs.first() {
        let name = person_display_for_handle(g.db, g.idx, &child.handle);
        if !name.is_empty() {
            return name;
        }
    }
    family.gramps_id.clone()
}

/// Generate `content/families/_index.md` (sorted link list) and one page
/// per family.
pub fn generate(g: &Generator) -> Result<(), Error> {
    let mut sorted: Vec<(usize, &Family)> = g.db.families.iter().enumerate().collect();
    sorted.sort_by(|a, b| sort_key(a.1).cmp(&sort_key(b.1)));

    let mut index_body = String::new();
    for (index, family) in &sorted {
        let slug = g.slug(&family.gramps_id);
        let display = family_display_name(g, family);
        let title = family.gramps_id.clone();
        let index_label = if display != family.gramps_id {
            format!("{} ({})", display, family.gramps_id)
        } else {
            family.gramps_id.clone()
        };
        index_body.push_str(&format!(
            "- [{label}](/families/{slug}/)\n",
            label = index_label
        ));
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

        // F0000 sorts before F0001 by gramps_id
        assert!(
            lines[0].contains("F0000"),
            "first family should be F0000, got: {}",
            lines[0]
        );
        assert!(
            lines[1].contains("F0001"),
            "second family should be F0001, got: {}",
            lines[1]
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
        assert_eq!(front["title"].as_str(), Some("F0001"));
        assert_eq!(front["template"].as_str(), Some("family.html"));
        assert_eq!(front["extra"]["gramps_id"].as_str(), Some("F0001"));
        assert_eq!(
            front["extra"]["properties"]["Rel type"].as_str(),
            Some("Married")
        );
        assert_eq!(
            front["extra"]["properties"]["Father"].as_str(),
            Some("I0002")
        );
        assert_eq!(
            front["extra"]["properties"]["Mother"].as_str(),
            Some("I0003")
        );
        assert_eq!(
            front["extra"]["properties"]["Children"].as_str(),
            Some("I0001")
        );

        // Outgoing links: father, mother, child
        let links = front["extra"]["links"].as_table().unwrap();
        let people = links["people"].as_array().unwrap();
        assert_eq!(people.len(), 3);
        let labels: Vec<&str> = people
            .iter()
            .map(|v| v["label"].as_str().unwrap())
            .collect();
        assert!(labels.contains(&"I0002"));
        assert!(labels.contains(&"I0003"));
        assert!(labels.contains(&"I0001"));

        // Incoming links: Harry (child_of) and Jane (parent_in) reference this family
        let referenced_by = front["extra"]["referenced_by"].as_table().unwrap();
        let people = referenced_by["people"].as_array().unwrap();
        assert_eq!(people.len(), 2);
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
