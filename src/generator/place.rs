//! Place page generation: section index + item pages.

use crate::error::Error;
use crate::generator::{Generator, links_table, properties_table};
use crate::index::ResolvedIndex;
use crate::model::{GrampsDatabase, ObjectRef, Place};

/// Sort key for the places index: name (case-insensitive), then gramps ID.
fn sort_key(place: &Place) -> (String, String) {
    (place.name.to_lowercase(), place.gramps_id.to_lowercase())
}

/// Resolve a handle to a place display name, falling back to gramps ID.
fn parent_name_for_handle(
    db: &GrampsDatabase,
    idx: &ResolvedIndex,
    handle: &str,
) -> Option<String> {
    let obj_ref = idx.by_handle(handle)?;
    Some(db.places[obj_ref.index].name.clone())
}

/// Build the `[extra]` TOML table for one place page.
fn place_extra(g: &Generator, place_index: usize, place: &Place) -> toml::Value {
    let obj_ref = ObjectRef::place(place_index);

    let mut props: Vec<(&str, String)> = Vec::new();

    if let Some(ptype) = &place.place_type
        && !ptype.is_empty()
    {
        props.push(("Place type", ptype.clone()));
    }

    props.push(("Name", place.name.clone()));

    if let Some(parent_handle) = &place.parent
        && let Some(name) = parent_name_for_handle(g.db, g.idx, parent_handle)
    {
        props.push(("Parent place", name));
    }

    let prop_pairs: Vec<(&str, &str)> = props
        .iter()
        .map(|(key, value)| (*key, value.as_str()))
        .collect();

    let mut extra = toml::map::Map::new();
    extra.insert(
        "gramps_id".into(),
        toml::Value::String(place.gramps_id.clone()),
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

/// Generate `content/places/_index.md` (sorted link list) and one page per
/// place.
pub fn generate(g: &Generator) -> Result<(), Error> {
    let mut sorted: Vec<(usize, &Place)> = g.db.places.iter().enumerate().collect();
    sorted.sort_by(|a, b| sort_key(a.1).cmp(&sort_key(b.1)));

    let mut index_body = String::new();
    for (index, place) in &sorted {
        let slug = g.slug(&place.gramps_id);
        let title = place.name.clone();
        let index_label = format!("{} ({})", place.name, place.gramps_id);
        index_body.push_str(&format!(
            "- [{label}](/places/{slug}/)\n",
            label = index_label
        ));
        let extra = place_extra(g, *index, place);
        let path = g
            .output_dir
            .join("content")
            .join("places")
            .join(format!("{slug}.md"));
        g.write_page(&path, &title, "place.html", Some(extra), "")?;
    }

    let index_path = g
        .output_dir
        .join("content")
        .join("places")
        .join("_index.md");
    g.write_page(&index_path, "Places", "section.html", None, &index_body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generator::Generator;
    use crate::model::{GrampsDatabase, Place};

    /// A small database with places and a parent-child hierarchy.
    fn sample_db() -> GrampsDatabase {
        let mut db = GrampsDatabase::new();

        // Place 0: Region with no parent
        db.places.push(Place {
            handle: "pl1".into(),
            gramps_id: "P0001".into(),
            place_type: Some("Region".into()),
            name: "Midwest".into(),
            parent: None,
            note_refs: vec![],
            media_refs: vec![],
        });
        // Place 1: City with a parent (Region)
        db.places.push(Place {
            handle: "pl2".into(),
            gramps_id: "P0000".into(),
            place_type: Some("City".into()),
            name: "Whiskerton".into(),
            parent: Some("pl1".into()),
            note_refs: vec![],
            media_refs: vec![],
        });

        db
    }

    fn frontmatter_of(g: &Generator, relative: &str) -> toml::Value {
        crate::generator::parse_frontmatter(&g.output_dir.join(relative)).unwrap()
    }

    #[test]
    fn place_index_sorted_by_name_then_gramps_id() {
        let db = sample_db();
        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        let raw = std::fs::read_to_string(tmp.path().join("content/places/_index.md")).unwrap();
        let markdown = raw.split_once("\n+++\n").unwrap().1;
        let lines: Vec<&str> = markdown.lines().collect();

        // Midwest sorts before Whiskerton alphabetically
        assert!(
            lines[0].contains("Midwest"),
            "first should be Midwest, got: {}",
            lines[0]
        );
        assert!(
            lines[1].contains("Whiskerton"),
            "second should be Whiskerton, got: {}",
            lines[1]
        );
    }

    #[test]
    fn place_page_has_expected_frontmatter() {
        let db = sample_db();
        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        // P0001 (Midwest) — no parent
        let front = frontmatter_of(&g, "content/places/p0001.md");
        assert_eq!(front["title"].as_str(), Some("Midwest"));
        assert_eq!(front["template"].as_str(), Some("place.html"));
        assert_eq!(front["extra"]["gramps_id"].as_str(), Some("P0001"));
        assert_eq!(
            front["extra"]["properties"]["Place type"].as_str(),
            Some("Region")
        );
        assert_eq!(
            front["extra"]["properties"]["Name"].as_str(),
            Some("Midwest")
        );
        assert!(
            !front["extra"]["properties"]
                .as_table()
                .unwrap()
                .contains_key("Parent place")
        );
    }

    #[test]
    fn place_with_parent_includes_parent_property() {
        let db = sample_db();
        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        // P0000 (Whiskerton) — parent is P0001 (Midwest)
        let front = frontmatter_of(&g, "content/places/p0000.md");
        assert_eq!(front["title"].as_str(), Some("Whiskerton"));
        assert_eq!(front["extra"]["gramps_id"].as_str(), Some("P0000"));
        assert_eq!(
            front["extra"]["properties"]["Place type"].as_str(),
            Some("City")
        );
        assert_eq!(
            front["extra"]["properties"]["Name"].as_str(),
            Some("Whiskerton")
        );
        assert_eq!(
            front["extra"]["properties"]["Parent place"].as_str(),
            Some("Midwest")
        );
    }

    #[test]
    fn place_without_place_type_omits_type_property() {
        let mut db = GrampsDatabase::new();
        db.places.push(Place {
            handle: "pl1".into(),
            gramps_id: "P0000".into(),
            place_type: None,
            name: "Nowhere".into(),
            parent: None,
            note_refs: vec![],
            media_refs: vec![],
        });

        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        let front = frontmatter_of(&g, "content/places/p0000.md");
        let props = front["extra"]["properties"].as_table().unwrap();
        assert!(props.contains_key("Name"));
        assert!(!props.contains_key("Place type"));
        assert!(!props.contains_key("Parent place"));
    }

    #[test]
    fn place_name_and_type_properties_render_from_attribute_form() {
        // Mirrors the parser output for <pname value="England"/> together with
        // <placeobj type="Country"/>.
        let mut db = GrampsDatabase::new();
        db.places.push(Place {
            handle: "pl1".into(),
            gramps_id: "P0000".into(),
            place_type: Some("Country".into()),
            name: "England".into(),
            parent: None,
            note_refs: vec![],
            media_refs: vec![],
        });

        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        let front = frontmatter_of(&g, "content/places/p0000.md");
        assert_eq!(front["title"].as_str(), Some("England"));
        assert_eq!(
            front["extra"]["properties"]["Name"].as_str(),
            Some("England")
        );
        assert_eq!(
            front["extra"]["properties"]["Place type"].as_str(),
            Some("Country")
        );
    }
}
