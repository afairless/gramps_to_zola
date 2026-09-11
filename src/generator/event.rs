//! Event page generation: section index + item pages.

use crate::error::Error;
use crate::generator::label::{event_description, link_label};
use crate::generator::{Generator, links_table, properties_table};
use crate::index::ResolvedIndex;
use crate::model::{Event, GrampsDatabase, ObjectRef};

/// Sort key: date.year (None sorts last), then gramps_id.
fn sort_key(event: &Event) -> (i32, String) {
    (
        event.date.as_ref().and_then(|d| d.year).unwrap_or(i32::MAX),
        event.gramps_id.to_lowercase(),
    )
}

/// Resolve a place handle to its display name.
fn place_name_for_handle(db: &GrampsDatabase, idx: &ResolvedIndex, handle: &str) -> Option<String> {
    let obj_ref = idx.by_handle(handle)?;
    Some(db.places[obj_ref.index].name.clone())
}

/// Build the `[extra]` TOML table for one event page.
fn event_extra(g: &Generator, event_index: usize, event: &Event) -> toml::Value {
    let obj_ref = ObjectRef::event(event_index);

    let mut props: Vec<(&str, String)> = Vec::new();
    props.push(("Event type", event.event_type.clone()));

    if let Some(date) = &event.date {
        if !date.raw.is_empty() {
            props.push(("Date", date.raw.clone()));
        } else if let Some(year) = date.year {
            // syear-only dates have no raw string; surface the derived year
            // so the Date property is not dropped entirely.
            props.push(("Date", format!("{year}")));
        }
    }
    if let Some(place_handle) = &event.place
        && let Some(name) = place_name_for_handle(g.db, g.idx, place_handle)
    {
        props.push(("Place", name));
    }
    if let Some(desc) = &event.description
        && !desc.is_empty()
    {
        props.push(("Description", desc.clone()));
    }

    let prop_pairs: Vec<(&str, &str)> = props
        .iter()
        .map(|(key, value)| (*key, value.as_str()))
        .collect();

    let mut extra = toml::map::Map::new();
    extra.insert(
        "gramps_id".into(),
        toml::Value::String(event.gramps_id.clone()),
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

/// Generate `content/events/_index.md` (sorted link list) and one page per
/// event.
pub fn generate(g: &Generator) -> Result<(), Error> {
    let mut sorted: Vec<(usize, &Event)> = g.db.events.iter().enumerate().collect();
    sorted.sort_by(|a, b| sort_key(a.1).cmp(&sort_key(b.1)));

    let mut index_body = String::new();
    for (index, event) in &sorted {
        let slug = g.slug(&event.gramps_id);
        let title = event_description(g.db, g.idx, *index, event);
        let index_label = link_label(g.db, g.idx, ObjectRef::event(*index));
        index_body.push_str(&format!(
            "- [{label}](/events/{slug}/)\n",
            label = index_label
        ));
        let extra = event_extra(g, *index, event);
        let path = g
            .output_dir
            .join("content")
            .join("events")
            .join(format!("{slug}.md"));
        g.write_page(&path, &title, "event.html", Some(extra), "")?;
    }

    let index_path = g
        .output_dir
        .join("content")
        .join("events")
        .join("_index.md");
    g.write_page(&index_path, "Events", "section.html", None, &index_body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generator::Generator;
    use crate::model::{
        DateVal, Event, EventRef, Family, Gender, GrampsDatabase, Name, Person, Place,
    };

    /// A small database with events and connected places/people.
    fn sample_db() -> GrampsDatabase {
        let mut db = GrampsDatabase::new();

        db.people.push(Person {
            handle: "p1".into(),
            gramps_id: "I0000".into(),
            gender: Gender::Male,
            names: vec![Name {
                name_type: None,
                first_name: Some("Harry".into()),
                surname: Some("Meowser".into()),
                call_name: None,
                suffix: None,
                title: None,
                display_name: "Harry Meowser".into(),
            }],
            event_refs: vec![
                EventRef {
                    handle: "e1".into(),
                    role: Some("Primary".into()),
                },
                EventRef {
                    handle: "e2".into(),
                    role: Some("Primary".into()),
                },
            ],
            child_of: vec![],
            parent_in: vec![],
            note_refs: vec![],
            media_refs: vec![],
        });
        db.people.push(Person {
            handle: "p2".into(),
            gramps_id: "I0001".into(),
            gender: Gender::Female,
            names: vec![],
            event_refs: vec![EventRef {
                handle: "e3".into(),
                role: Some("Family".into()),
            }],
            child_of: vec![],
            parent_in: vec![],
            note_refs: vec![],
            media_refs: vec![],
        });

        db.families.push(Family {
            handle: "f1".into(),
            gramps_id: "F0000".into(),
            rel_type: "Married".into(),
            father: None,
            mother: None,
            child_refs: vec![],
            event_refs: vec![EventRef {
                handle: "e3".into(),
                role: Some("Family".into()),
            }],
            note_refs: vec![],
            media_refs: vec![],
        });

        // Event 1: Birth with date, place, description
        db.events.push(Event {
            handle: "e1".into(),
            gramps_id: "E0001".into(),
            event_type: "Birth".into(),
            date: Some(DateVal {
                raw: "1867-03-15".into(),
                year: Some(1867),
            }),
            place: Some("pl1".into()),
            description: Some("Birth of Harry Meowser".into()),
            note_refs: vec![],
            media_refs: vec![],
        });
        // Event 2: Death with date, no place, no description
        db.events.push(Event {
            handle: "e2".into(),
            gramps_id: "E0000".into(),
            event_type: "Death".into(),
            date: Some(DateVal {
                raw: "1934-01-02".into(),
                year: Some(1934),
            }),
            place: None,
            description: None,
            note_refs: vec![],
            media_refs: vec![],
        });
        // Event 3: Marriage with no date, no place, no description
        db.events.push(Event {
            handle: "e3".into(),
            gramps_id: "E0002".into(),
            event_type: "Marriage".into(),
            date: None,
            place: None,
            description: None,
            note_refs: vec![],
            media_refs: vec![],
        });

        db.places.push(Place {
            handle: "pl1".into(),
            gramps_id: "P0000".into(),
            place_type: Some("City".into()),
            name: "Whiskerton".into(),
            parent: None,
            note_refs: vec![],
            media_refs: vec![],
        });

        db
    }

    fn frontmatter_of(g: &Generator, relative: &str) -> toml::Value {
        crate::generator::parse_frontmatter(&g.output_dir.join(relative)).unwrap()
    }

    #[test]
    fn event_index_sorted_by_year_then_gramps_id() {
        let db = sample_db();
        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        let raw = std::fs::read_to_string(tmp.path().join("content/events/_index.md")).unwrap();
        let markdown = raw.split_once("\n+++\n").unwrap().1;
        let lines: Vec<&str> = markdown.lines().collect();

        // Birth (1867) sorts before Death (1934), Marriage (no year) sorts last.
        assert!(
            lines[0].contains("Birth"),
            "first should be Birth (1867), got: {}",
            lines[0]
        );
        assert!(
            lines[1].contains("Death"),
            "second should be Death (1934), got: {}",
            lines[1]
        );
        assert!(
            lines[2].contains("Marriage"),
            "last should be Marriage (no year), got: {}",
            lines[2]
        );
    }

    #[test]
    fn event_index_lines_use_participant_labels() {
        let db = sample_db();
        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        let raw = std::fs::read_to_string(tmp.path().join("content/events/_index.md")).unwrap();
        let markdown = raw.split_once("\n+++\n").unwrap().1;
        let lines: Vec<&str> = markdown.lines().collect();
        assert_eq!(
            lines[0], "- [Birth of Harry Meowser (E0001)](/events/e0001/)",
            "Birth names its Primary participant"
        );
        assert_eq!(
            lines[1], "- [Death of Harry Meowser (E0000)](/events/e0000/)",
            "Death names its Primary participant"
        );
        // Marriage has only a Family-role person: fall back to all
        // participants (here unnamed, so the bare ID).
        assert_eq!(lines[2], "- [Marriage of I0001 (E0002)](/events/e0002/)");
    }

    #[test]
    fn event_page_has_expected_frontmatter() {
        let db = sample_db();
        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        let front = frontmatter_of(&g, "content/events/e0001.md");
        assert_eq!(front["title"].as_str(), Some("Birth of Harry Meowser"));
        assert_eq!(front["template"].as_str(), Some("event.html"));
        assert_eq!(front["extra"]["gramps_id"].as_str(), Some("E0001"));
        assert_eq!(
            front["extra"]["properties"]["Event type"].as_str(),
            Some("Birth")
        );
        assert_eq!(
            front["extra"]["properties"]["Date"].as_str(),
            Some("1867-03-15")
        );
        assert_eq!(
            front["extra"]["properties"]["Place"].as_str(),
            Some("Whiskerton")
        );
        assert_eq!(
            front["extra"]["properties"]["Description"].as_str(),
            Some("Birth of Harry Meowser")
        );
    }

    #[test]
    fn event_without_date_place_or_description_omits_optional_properties() {
        let db = sample_db();
        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        let front = frontmatter_of(&g, "content/events/e0002.md");
        let props = front["extra"]["properties"].as_table().unwrap();
        assert_eq!(
            props["Event type"].as_str(),
            Some("Marriage"),
            "event type should always be present"
        );
        assert!(!props.contains_key("Date"));
        assert!(!props.contains_key("Place"));
        assert!(!props.contains_key("Description"));
    }

    #[test]
    fn event_page_renders_year_when_raw_date_empty() {
        // An event whose date survived only via <syear> has an empty raw
        // string; the derived year must still surface as the Date property.
        let mut db = GrampsDatabase::new();
        db.events.push(Event {
            handle: "e1".into(),
            gramps_id: "E0000".into(),
            event_type: "Birth".into(),
            date: Some(DateVal {
                raw: "".into(),
                year: Some(1867),
            }),
            place: None,
            description: None,
            note_refs: vec![],
            media_refs: vec![],
        });

        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        let front = frontmatter_of(&g, "content/events/e0000.md");
        assert_eq!(
            front["extra"]["properties"]["Date"].as_str(),
            Some("1867"),
            "syear-only events must still render a Date property"
        );
    }

    #[test]
    fn event_index_sorts_syear_only_events_by_year() {
        // Events with no raw date string (syear-derived years only) must sort
        // chronologically by year, not by Gramps ID.
        let mut db = GrampsDatabase::new();
        db.events.push(Event {
            handle: "e1".into(),
            gramps_id: "E0001".into(),
            event_type: "Death".into(),
            date: Some(DateVal {
                raw: "".into(),
                year: Some(1900),
            }),
            place: None,
            description: None,
            note_refs: vec![],
            media_refs: vec![],
        });
        db.events.push(Event {
            handle: "e2".into(),
            gramps_id: "E0000".into(),
            event_type: "Birth".into(),
            date: Some(DateVal {
                raw: "".into(),
                year: Some(1800),
            }),
            place: None,
            description: None,
            note_refs: vec![],
            media_refs: vec![],
        });

        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        let raw = std::fs::read_to_string(tmp.path().join("content/events/_index.md")).unwrap();
        let markdown = raw.split_once("\n+++\n").unwrap().1;
        let lines: Vec<&str> = markdown.lines().collect();
        assert!(
            lines[0].contains("Birth"),
            "Birth (1800) should sort before Death (1900), got: {}",
            lines[0]
        );
        assert!(
            lines[1].contains("Death"),
            "Death (1900) should sort after Birth (1800), got: {}",
            lines[1]
        );
    }
}
