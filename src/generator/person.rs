//! Person page generation: section index + item pages.

use crate::error::Error;
use crate::generator::name::{display_name, sort_key};
use crate::generator::{Generator, links_table, properties_table};
use crate::index::ResolvedIndex;
use crate::model::{Event, EventRef, Gender, GrampsDatabase, Name, ObjectRef, Person};

/// Find the first event of the given type among `event_refs`, ignoring
/// unresolved (dangling) handles.
fn find_event<'a>(
    db: &'a GrampsDatabase,
    idx: &ResolvedIndex,
    event_refs: &[EventRef],
    event_type: &str,
) -> Option<&'a Event> {
    for event_ref in event_refs {
        let obj_ref = idx.by_handle(&event_ref.handle)?;
        let event = &db.events[obj_ref.index];
        if event.event_type == event_type {
            return Some(event);
        }
    }
    None
}

/// Format "date, place" for a life event, omitting whichever is absent.
fn event_when_where(db: &GrampsDatabase, idx: &ResolvedIndex, event: &Event) -> String {
    let date = event.date.as_ref().map(|d| d.raw.as_str());
    let place = event
        .place
        .as_deref()
        .and_then(|handle| idx.by_handle(handle))
        .map(|obj_ref| db.places[obj_ref.index].name.as_str());
    match (date, place) {
        (Some(date), Some(place)) => format!("{date}, {place}"),
        (Some(date), None) => date.to_string(),
        (None, Some(place)) => place.to_string(),
        (None, None) => String::new(),
    }
}

/// All names with type labels, full parts and the display name, joined
/// for the properties list — e.g. `"Birth Name: Harry (Hazza) Meowser Jr."`.
/// Surfaces `call_name`, `suffix`, and `title` on every name.
fn names_display(person: &Person) -> String {
    person
        .names
        .iter()
        .map(render_one_name)
        .collect::<Vec<_>>()
        .join("; ")
}

/// Render one name with its type label and its full parts.
fn render_one_name(name: &Name) -> String {
    let label = name
        .name_type
        .as_deref()
        .filter(|label| !label.is_empty())
        .unwrap_or("Name");
    // Full name parts in short-name order — title, first, call name in
    // parens, surname, suffix — e.g. "Harry (Hazza) Meowser Jr.". Parts
    // that are absent are omitted; a name with no parts falls back to the
    // parsed display name (e.g. "Cher").
    let mut pieces: Vec<String> = Vec::new();
    if let Some(title) = name.title.as_deref().filter(|s| !s.is_empty()) {
        pieces.push(title.to_string());
    }
    if let Some(first) = name.first_name.as_deref().filter(|s| !s.is_empty()) {
        pieces.push(first.to_string());
    }
    if let Some(call) = name.call_name.as_deref().filter(|s| !s.is_empty()) {
        pieces.push(format!("({call})"));
    }
    if let Some(surname) = name.surname.as_deref().filter(|s| !s.is_empty()) {
        pieces.push(surname.to_string());
    }
    if let Some(suffix) = name.suffix.as_deref().filter(|s| !s.is_empty()) {
        pieces.push(suffix.to_string());
    }
    let rendered = if pieces.is_empty() {
        name.display_name.clone()
    } else {
        pieces.join(" ")
    };
    format!("{label}: {rendered}")
}

/// Build the `[extra]` TOML table for one person page.
fn person_extra(g: &Generator, person_index: usize, person: &Person) -> toml::Value {
    let obj_ref = ObjectRef::person(person_index);

    let mut props: Vec<(&str, String)> = Vec::new();
    let gender = match person.gender {
        Gender::Male => "Male",
        Gender::Female => "Female",
        Gender::Unknown => "Unknown",
        Gender::Other => "Other",
    };
    props.push(("Gender", gender.to_string()));

    if let Some(event) = find_event(g.db, g.idx, &person.event_refs, "Birth") {
        let when_where = event_when_where(g.db, g.idx, event);
        if !when_where.is_empty() {
            props.push(("Birth", when_where));
        }
    }
    if let Some(event) = find_event(g.db, g.idx, &person.event_refs, "Death") {
        let when_where = event_when_where(g.db, g.idx, event);
        if !when_where.is_empty() {
            props.push(("Death", when_where));
        }
    }

    let names = names_display(person);
    if !names.is_empty() {
        props.push(("Names", names));
    }

    let prop_pairs: Vec<(&str, &str)> = props
        .iter()
        .map(|(key, value)| (*key, value.as_str()))
        .collect();

    let mut extra = toml::map::Map::new();
    extra.insert(
        "gramps_id".into(),
        toml::Value::String(person.gramps_id.clone()),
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

/// Generate `content/people/_index.md` (sorted link list) and one page per
/// person.
pub fn generate(g: &Generator) -> Result<(), Error> {
    let mut sorted: Vec<(usize, &Person)> = g.db.people.iter().enumerate().collect();
    sorted.sort_by(|a, b| sort_key(a.1).cmp(&sort_key(b.1)));

    let mut index_body = String::new();
    for (index, person) in &sorted {
        let slug = g.slug(&person.gramps_id);
        let display = display_name(person);
        index_body.push_str(&format!(
            "- [{display} ({})](/people/{slug}/)\n",
            person.gramps_id
        ));
        let title = display.to_string();
        let extra = person_extra(g, *index, person);
        let path = g
            .output_dir
            .join("content")
            .join("people")
            .join(format!("{slug}.md"));
        g.write_page(&path, &title, "person.html", Some(extra), "")?;
    }

    let index_path = g
        .output_dir
        .join("content")
        .join("people")
        .join("_index.md");
    g.write_page(&index_path, "People", "section.html", None, &index_body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{DateVal, Name};

    /// A small database: three people, a birth event for one of them, and
    /// a family in which one person is a child. The third person carries
    /// two names (Birth Name + Married Name) with extras.
    fn sample_db() -> GrampsDatabase {
        let mut db = GrampsDatabase::new();
        db.people.push(Person {
            handle: "p1".into(),
            gramps_id: "I0001".into(),
            gender: Gender::Female,
            names: vec![Name {
                name_type: Some("Birth Name".into()),
                first_name: Some("Molly".into()),
                surname: Some("Meowser".into()),
                call_name: None,
                suffix: None,
                title: None,
                display_name: "Molly Meowser".into(),
            }],
            event_refs: vec![],
            child_of: vec![],
            parent_in: vec![],
            note_refs: vec![],
            media_refs: vec![],
        });
        db.people.push(Person {
            handle: "p2".into(),
            gramps_id: "I0000".into(),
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
            event_refs: vec![EventRef {
                handle: "e1".into(),
                role: Some("Primary".into()),
            }],
            child_of: vec!["f1".into()],
            parent_in: vec![],
            note_refs: vec![],
            media_refs: vec![],
        });
        db.people.push(Person {
            handle: "p4".into(),
            gramps_id: "I0002".into(),
            gender: Gender::Female,
            names: vec![
                Name {
                    name_type: Some("Birth Name".into()),
                    first_name: Some("Anna".into()),
                    surname: Some("Powers".into()),
                    call_name: Some("Annie".into()),
                    suffix: None,
                    title: None,
                    display_name: "Anna Powers".into(),
                },
                Name {
                    name_type: Some("Married Name".into()),
                    first_name: Some("Anna".into()),
                    surname: Some("Furball".into()),
                    call_name: None,
                    suffix: Some("Jr.".into()),
                    title: None,
                    display_name: "Anna Furball".into(),
                },
            ],
            event_refs: vec![],
            child_of: vec![],
            parent_in: vec![],
            note_refs: vec![],
            media_refs: vec![],
        });
        db.families.push(crate::model::Family {
            handle: "f1".into(),
            gramps_id: "F0000".into(),
            rel_type: "Married".into(),
            father: Some("p3".into()),
            mother: None,
            child_refs: vec![crate::model::ChildRef {
                handle: "p2".into(),
                father_rel: None,
                mother_rel: None,
            }],
            event_refs: vec![],
            note_refs: vec![],
            media_refs: vec![],
        });
        db.events.push(Event {
            handle: "e1".into(),
            gramps_id: "E0000".into(),
            event_type: "Birth".into(),
            date: Some(DateVal {
                raw: "1867-03-15".into(),
                year: Some(1867),
            }),
            place: Some("pl1".into()),
            description: None,
            note_refs: vec![],
            media_refs: vec![],
        });
        db.places.push(crate::model::Place {
            handle: "pl1".into(),
            gramps_id: "P0000".into(),
            place_type: Some("City".into()),
            name: "Meowville".into(),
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
    fn index_lists_people_sorted_by_surname_then_id() {
        let db = sample_db();
        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        let raw = std::fs::read_to_string(tmp.path().join("content/people/_index.md")).unwrap();
        let markdown = raw.split_once("\n+++\n").unwrap().1;
        let lines: Vec<&str> = markdown.lines().collect();
        assert_eq!(
            lines[0], "- [Harry Meowser (I0000)](/people/i0000/)",
            "same surname sorts by gramps ID"
        );
        assert_eq!(lines[1], "- [Molly Meowser (I0001)](/people/i0001/)");
        assert_eq!(
            lines[2], "- [Anna Powers (I0002)](/people/i0002/)",
            "later surname sorts after Meowser"
        );
    }

    #[test]
    fn person_page_prefers_birth_name_for_title_and_index() {
        let db = sample_db();
        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        // Anna has both a Birth Name and a Married Name; the Birth Name
        // must win for both the page title and the people index line.
        let front = frontmatter_of(&g, "content/people/i0002.md");
        assert_eq!(
            front["title"].as_str(),
            Some("Anna Powers"),
            "title comes from the Birth Name"
        );

        let raw = std::fs::read_to_string(tmp.path().join("content/people/_index.md")).unwrap();
        let markdown = raw.split_once("\n+++\n").unwrap().1;
        assert!(
            markdown
                .lines()
                .any(|line| { line == "- [Anna Powers (I0002)](/people/i0002/)" }),
            "index uses the Birth Name"
        );
    }

    #[test]
    fn person_page_lists_all_names_with_types_and_extras() {
        let db = sample_db();
        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        // Every name is listed with its type label; the call name (Annie)
        // and suffix (Jr.) surface inside the rendered parts.
        let front = frontmatter_of(&g, "content/people/i0002.md");
        let names = front["extra"]["properties"]["Names"].as_str().unwrap();
        assert_eq!(
            names,
            "Birth Name: Anna (Annie) Powers; Married Name: Anna Furball Jr."
        );
    }

    #[test]
    fn person_without_birth_name_uses_first_name() {
        let mut db = GrampsDatabase::new();
        db.people.push(Person {
            handle: "p5".into(),
            gramps_id: "I0003".into(),
            gender: Gender::Female,
            names: vec![
                Name {
                    name_type: Some("Nickname".into()),
                    first_name: Some("Dolly".into()),
                    surname: Some("Meowser".into()),
                    call_name: Some("Dot".into()),
                    suffix: None,
                    title: None,
                    display_name: "Dolly Meowser".into(),
                },
                Name {
                    name_type: Some("Married Name".into()),
                    first_name: Some("Dolly".into()),
                    surname: Some("Jones".into()),
                    call_name: None,
                    suffix: None,
                    title: None,
                    display_name: "Dolly Jones".into(),
                },
            ],
            event_refs: vec![],
            child_of: vec![],
            parent_in: vec![],
            note_refs: vec![],
            media_refs: vec![],
        });
        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        // No "Birth Name" in the list, so names[0] stays canonical.
        let front = frontmatter_of(&g, "content/people/i0003.md");
        assert_eq!(front["title"].as_str(), Some("Dolly Meowser"));
        let raw = std::fs::read_to_string(tmp.path().join("content/people/_index.md")).unwrap();
        let markdown = raw.split_once("\n+++\n").unwrap().1;
        assert!(markdown.contains("- [Dolly Meowser (I0003)](/people/i0003/)"));
    }

    #[test]
    fn person_page_has_expected_frontmatter() {
        let db = sample_db();
        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        let front = frontmatter_of(&g, "content/people/i0000.md");
        assert_eq!(front["title"].as_str(), Some("Harry Meowser"));
        assert_eq!(front["template"].as_str(), Some("person.html"));
        assert_eq!(front["extra"]["gramps_id"].as_str(), Some("I0000"));
        assert_eq!(
            front["extra"]["properties"]["Gender"].as_str(),
            Some("Male")
        );
        assert_eq!(
            front["extra"]["properties"]["Birth"].as_str(),
            Some("1867-03-15, Meowville")
        );
        assert_eq!(
            front["extra"]["properties"]["Names"].as_str(),
            Some("Birth Name: Harry Meowser")
        );

        // Outgoing links: birth event and the family the person is a child of.
        let links = front["extra"]["links"].as_table().unwrap();
        let families = links["families"].as_array().unwrap();
        assert_eq!(families[0]["label"].as_str(), Some("F0000"));
        assert_eq!(families[0]["url"].as_str(), Some("/families/f0000/"));
        let events = links["events"].as_array().unwrap();
        assert_eq!(events[0]["url"].as_str(), Some("/events/e0000/"));

        // Incoming links: the family references this person as a child.
        let referenced_by = front["extra"]["referenced_by"].as_table().unwrap();
        let families = referenced_by["families"].as_array().unwrap();
        assert_eq!(families[0]["label"].as_str(), Some("F0000"));
    }

    #[test]
    fn person_without_events_omits_birth_death_properties() {
        let db = sample_db();
        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        let front = frontmatter_of(&g, "content/people/i0001.md");
        let props = front["extra"]["properties"].as_table().unwrap();
        assert!(props.contains_key("Gender"));
        assert!(!props.contains_key("Birth"));
        assert!(!props.contains_key("Death"));
    }
}
