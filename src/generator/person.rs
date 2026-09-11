//! Person page generation: section index + item pages.

use crate::error::Error;
use crate::generator::name::{display_name, sort_key};
use crate::generator::{Generator, links_table, properties_table};
use crate::index::ResolvedIndex;
use crate::model::{Event, EventRef, Gender, GrampsDatabase, Name, ObjectRef, ObjectType, Person};
use crate::zola_init::{is_image_mime, media_copy_target};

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

/// The date string for a life-event row: the raw date, or the derived
/// year when the date survived only via `<syear>`, or empty.
fn event_date_display(event: &Event) -> String {
    match &event.date {
        Some(date) if !date.raw.is_empty() => date.raw.clone(),
        Some(date) => date.year.map(|year| year.to_string()).unwrap_or_default(),
        None => String::new(),
    }
}

/// Build one `{ type, date, place, role, url }` row for a resolved event
/// reference. Dangling handles are skipped, mirroring `find_event`.
fn event_row(g: &Generator, event_ref: &EventRef) -> Option<toml::Value> {
    let obj_ref = g.idx.by_handle(&event_ref.handle)?;
    let event = &g.db.events[obj_ref.index];
    let place = event
        .place
        .as_deref()
        .and_then(|handle| g.idx.by_handle(handle))
        .map(|obj_ref| g.db.places[obj_ref.index].name.clone())
        .unwrap_or_default();

    let mut row = toml::map::Map::new();
    row.insert("type".into(), toml::Value::String(event.event_type.clone()));
    row.insert(
        "date".into(),
        toml::Value::String(event_date_display(event)),
    );
    row.insert("place".into(), toml::Value::String(place));
    // The role's default in Gramps is "Primary"; an absent role renders
    // that default rather than an empty label.
    row.insert(
        "role".into(),
        toml::Value::String(event_ref.role.as_deref().unwrap_or("Primary").to_string()),
    );
    row.insert(
        "url".into(),
        toml::Value::String(format!("/events/{}/", g.slug(&event.gramps_id))),
    );
    Some(toml::Value::Table(row))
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

/// Resolve person handles to `{ id, label, url }` rows for the family
/// section, deduped by gramps ID in first-seen order. Dangling and
/// non-person handles are skipped, mirroring `event_row`.
fn family_members(g: &Generator, handles: &Vec<String>) -> Vec<toml::Value> {
    let mut seen: Vec<String> = Vec::new();
    let mut rows: Vec<toml::Value> = Vec::new();
    for handle in handles {
        let person = match g.idx.by_handle(handle) {
            Some(obj_ref) if obj_ref.object_type == ObjectType::Person => {
                &g.db.people[obj_ref.index]
            }
            _ => continue,
        };
        if seen.contains(&person.gramps_id) {
            continue;
        }
        seen.push(person.gramps_id.clone());
        let mut row = toml::map::Map::new();
        row.insert("id".into(), toml::Value::String(person.gramps_id.clone()));
        row.insert(
            "label".into(),
            toml::Value::String(display_name(person).to_string()),
        );
        row.insert(
            "url".into(),
            toml::Value::String(format!("/people/{}/", g.slug(&person.gramps_id))),
        );
        rows.push(toml::Value::Table(row));
    }
    rows
}

/// Build the `[extra.family]` table for a person: Parents / Siblings /
/// Partner(s) / Children navigation computed from the person's families
/// through the resolved index. Categories with no entries are omitted,
/// and `None` when the person has no family at all.
fn family_extra(g: &Generator, person: &Person) -> Option<toml::Value> {
    let mut parents: Vec<String> = Vec::new();
    let mut siblings: Vec<String> = Vec::new();
    let mut partners: Vec<String> = Vec::new();
    let mut children: Vec<String> = Vec::new();

    // Child families: the parents (father then mother per family) and the
    // other children, self excluded.
    for family_handle in &person.child_of {
        let family = match g.idx.by_handle(family_handle) {
            Some(obj_ref) if obj_ref.object_type == ObjectType::Family => {
                &g.db.families[obj_ref.index]
            }
            _ => continue,
        };
        if let Some(father) = family.father.as_deref() {
            parents.push(father.to_string());
        }
        if let Some(mother) = family.mother.as_deref() {
            parents.push(mother.to_string());
        }
        for child_ref in &family.child_refs {
            if child_ref.handle == person.handle {
                continue;
            }
            siblings.push(child_ref.handle.clone());
        }
    }

    // Parent families: the *other* parent — the mother when this person is
    // the father, the father when this person is the mother — and every
    // child.
    for family_handle in &person.parent_in {
        let family = match g.idx.by_handle(family_handle) {
            Some(obj_ref) if obj_ref.object_type == ObjectType::Family => {
                &g.db.families[obj_ref.index]
            }
            _ => continue,
        };
        let partner = match family.father.as_deref() {
            Some(father) if *father == person.handle => family.mother.as_deref(),
            _ => family.father.as_deref(),
        };
        if let Some(partner) = partner {
            partners.push(partner.to_string());
        }
        for child_ref in &family.child_refs {
            children.push(child_ref.handle.clone());
        }
    }

    let mut family = toml::map::Map::new();
    let mut categories = 0;
    let rows = family_members(g, &parents);
    if !rows.is_empty() {
        family.insert("parents".into(), toml::Value::Array(rows));
        categories += 1;
    }
    let rows = family_members(g, &siblings);
    if !rows.is_empty() {
        family.insert("siblings".into(), toml::Value::Array(rows));
        categories += 1;
    }
    let rows = family_members(g, &partners);
    if !rows.is_empty() {
        family.insert("partners".into(), toml::Value::Array(rows));
        categories += 1;
    }
    let rows = family_members(g, &children);
    if !rows.is_empty() {
        family.insert("children".into(), toml::Value::Array(rows));
        categories += 1;
    }
    if categories == 0 {
        return None;
    }
    Some(toml::Value::Table(family))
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
        links_table(g.db, g.idx, g.idx.forward_links(obj_ref)),
    );
    extra.insert(
        "referenced_by".into(),
        links_table(g.db, g.idx, g.idx.reverse_links(obj_ref)),
    );
    let events: Vec<toml::Value> = person
        .event_refs
        .iter()
        .filter_map(|event_ref| event_row(g, event_ref))
        .collect();
    if !events.is_empty() {
        extra.insert("events".into(), toml::Value::Array(events));
    }
    // extra.portrait: the URL of the first media reference that resolves
    // to an image *and* whose file will actually be copied. Only the
    // parsed `image/*` mime qualifies — a non-image file that happens to
    // exist is never rendered as an image.
    let portrait = person
        .media_refs
        .iter()
        .filter_map(|handle| g.idx.by_handle(handle))
        .filter(|obj_ref| obj_ref.object_type == ObjectType::Media)
        .filter_map(|obj_ref| {
            let media = &g.db.media_objects[obj_ref.index];
            if !media.mime.as_deref().map(is_image_mime).unwrap_or(false) {
                return None;
            }
            g.source_file
                .and_then(|source_file| media_copy_target(source_file, g.output_dir, &media.path))
                .map(|copied| copied.url())
        })
        .next();
    if let Some(portrait) = portrait {
        extra.insert("portrait".into(), toml::Value::String(portrait));
    }
    if let Some(family) = family_extra(g, person) {
        extra.insert("family".into(), family);
    }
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
        let label = crate::generator::label::link_label(g.db, g.idx, ObjectRef::person(*index));
        index_body.push_str(&format!("- [{label}](/people/{slug}/)\n",));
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
    use crate::model::{DateVal, MediaObject, Name};

    /// A person with a single Birth Name and no events, notes, or media.
    fn named_person(
        handle: &str,
        gramps_id: &str,
        gender: Gender,
        first_name: &str,
        surname: &str,
        child_of: Vec<String>,
        parent_in: Vec<String>,
    ) -> Person {
        Person {
            handle: handle.to_string(),
            gramps_id: gramps_id.to_string(),
            gender,
            names: vec![Name {
                name_type: Some("Birth Name".into()),
                first_name: Some(first_name.to_string()),
                surname: Some(surname.to_string()),
                call_name: None,
                suffix: None,
                title: None,
                display_name: format!("{first_name} {surname}"),
            }],
            event_refs: vec![],
            child_of,
            parent_in,
            note_refs: vec![],
            media_refs: vec![],
        }
    }

    /// A small database in a three-generation shape: a grandparent family
    /// (George + Greta, children Harry and Dolly) recorded under two family
    /// entries, and a parent family (Harry + Jane, children Tom and Kit).
    /// Harry (I0000) is therefore a child in two families and a parent in
    /// one — the setup for the family-relationship tests. Molly (I0001)
    /// and Anna (I0002) stay unconnected; Anna carries two names (Birth
    /// Name + Married Name) with extras.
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
            event_refs: vec![
                EventRef {
                    handle: "e1".into(),
                    role: Some("Primary".into()),
                },
                EventRef {
                    handle: "e2".into(),
                    role: Some("Witness".into()),
                },
                EventRef {
                    handle: "e3".into(),
                    role: None,
                },
            ],
            child_of: vec!["f0".into(), "f1".into()],
            parent_in: vec!["f2".into()],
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

        // Generation 1 — grandparents (recorded under two family entries).
        db.people.push(named_person(
            "p0",
            "I0100",
            Gender::Male,
            "George",
            "Meowser",
            vec![],
            vec!["f0".into(), "f1".into()],
        ));
        db.people.push(named_person(
            "p3",
            "I0101",
            Gender::Female,
            "Greta",
            "Meowser",
            vec![],
            vec!["f0".into(), "f1".into()],
        ));
        // Generation 2 — Dolly (I0102), Harry's sibling (I0000).
        db.people.push(named_person(
            "p5",
            "I0102",
            Gender::Female,
            "Dolly",
            "Meowser",
            vec!["f0".into(), "f1".into()],
            vec![],
        ));
        // Generation 3 — Jane and the two children.
        db.people.push(named_person(
            "p6",
            "I0103",
            Gender::Female,
            "Jane",
            "Furball",
            vec![],
            vec!["f2".into()],
        ));
        db.people.push(named_person(
            "p7",
            "I0104",
            Gender::Male,
            "Tom",
            "Meowser",
            vec!["f2".into()],
            vec![],
        ));
        db.people.push(named_person(
            "p8",
            "I0105",
            Gender::Female,
            "Kit",
            "Meowser",
            vec!["f2".into()],
            vec![],
        ));

        // Grandparent family: George + Greta, children Harry and Dolly.
        db.families.push(crate::model::Family {
            handle: "f0".into(),
            gramps_id: "F0000".into(),
            rel_type: "Married".into(),
            father: Some("p0".into()),
            mother: Some("p3".into()),
            child_refs: vec![
                crate::model::ChildRef {
                    handle: "p2".into(),
                    father_rel: None,
                    mother_rel: None,
                },
                crate::model::ChildRef {
                    handle: "p5".into(),
                    father_rel: None,
                    mother_rel: None,
                },
            ],
            event_refs: vec![],
            note_refs: vec![],
            media_refs: vec![],
        });
        // The same couple under a second family entry — parents and
        // siblings must dedupe across Harry's child_of families.
        db.families.push(crate::model::Family {
            handle: "f1".into(),
            gramps_id: "F0001".into(),
            rel_type: "Married".into(),
            father: Some("p0".into()),
            mother: Some("p3".into()),
            child_refs: vec![
                crate::model::ChildRef {
                    handle: "p2".into(),
                    father_rel: None,
                    mother_rel: None,
                },
                crate::model::ChildRef {
                    handle: "p5".into(),
                    father_rel: None,
                    mother_rel: None,
                },
            ],
            event_refs: vec![],
            note_refs: vec![],
            media_refs: vec![],
        });
        // Parent family: Harry + Jane, children Tom and Kit.
        db.families.push(crate::model::Family {
            handle: "f2".into(),
            gramps_id: "F0002".into(),
            rel_type: "Married".into(),
            father: Some("p2".into()),
            mother: Some("p6".into()),
            child_refs: vec![
                crate::model::ChildRef {
                    handle: "p7".into(),
                    father_rel: None,
                    mother_rel: None,
                },
                crate::model::ChildRef {
                    handle: "p8".into(),
                    father_rel: None,
                    mother_rel: None,
                },
            ],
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
        db.events.push(Event {
            handle: "e2".into(),
            gramps_id: "E0001".into(),
            event_type: "Marriage".into(),
            date: Some(DateVal {
                raw: "1900-01-01".into(),
                year: Some(1900),
            }),
            place: Some("pl2".into()),
            description: None,
            note_refs: vec![],
            media_refs: vec![],
        });
        db.events.push(Event {
            handle: "e3".into(),
            gramps_id: "E0002".into(),
            event_type: "Graduation".into(),
            date: None,
            place: None,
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
        db.places.push(crate::model::Place {
            handle: "pl2".into(),
            gramps_id: "P0001".into(),
            place_type: Some("City".into()),
            name: "Whiskerville".into(),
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
            lines[0], "- [Jane Furball (I0103)](/people/i0103/)",
            "Furball sorts before every Meowser"
        );
        assert_eq!(
            lines[1], "- [Dolly Meowser (I0102)](/people/i0102/)",
            "same surname sorts by first name"
        );
        assert_eq!(lines[2], "- [George Meowser (I0100)](/people/i0100/)");
        assert_eq!(lines[3], "- [Greta Meowser (I0101)](/people/i0101/)");
        assert_eq!(
            lines[4], "- [Harry Meowser (I0000)](/people/i0000/)",
            "same surname and first name sort by gramps ID"
        );
        assert_eq!(lines[5], "- [Kit Meowser (I0105)](/people/i0105/)");
        assert_eq!(lines[6], "- [Molly Meowser (I0001)](/people/i0001/)");
        assert_eq!(lines[7], "- [Tom Meowser (I0104)](/people/i0104/)");
        assert_eq!(
            lines[8], "- [Anna Powers (I0002)](/people/i0002/)",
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
        assert_eq!(
            families[0]["label"].as_str(),
            Some("George Meowser & Greta Meowser (F0000)")
        );
        assert_eq!(families[0]["url"].as_str(), Some("/families/f0000/"));
        let events = links["events"].as_array().unwrap();
        assert_eq!(events[0]["url"].as_str(), Some("/events/e0000/"));

        // Incoming links: the family references this person as a child.
        let referenced_by = front["extra"]["referenced_by"].as_table().unwrap();
        let families = referenced_by["families"].as_array().unwrap();
        assert_eq!(
            families[0]["label"].as_str(),
            Some("George Meowser & Greta Meowser (F0000)")
        );
    }

    #[test]
    fn person_page_lists_all_events_with_roles() {
        let db = sample_db();
        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        // Every resolved event ref appears with type, date, place, role and
        // a URL from the slug scheme; absent roles default to "Primary".
        let front = frontmatter_of(&g, "content/people/i0000.md");
        let events = front["extra"]["events"].as_array().unwrap();
        assert_eq!(events.len(), 3, "all three event refs must be listed");

        assert_eq!(events[0]["type"].as_str(), Some("Birth"));
        assert_eq!(events[0]["date"].as_str(), Some("1867-03-15"));
        assert_eq!(events[0]["place"].as_str(), Some("Meowville"));
        assert_eq!(events[0]["role"].as_str(), Some("Primary"));
        assert_eq!(events[0]["url"].as_str(), Some("/events/e0000/"));

        assert_eq!(events[1]["type"].as_str(), Some("Marriage"));
        assert_eq!(events[1]["date"].as_str(), Some("1900-01-01"));
        assert_eq!(events[1]["place"].as_str(), Some("Whiskerville"));
        assert_eq!(events[1]["role"].as_str(), Some("Witness"));
        assert_eq!(events[1]["url"].as_str(), Some("/events/e0001/"));

        assert_eq!(events[2]["type"].as_str(), Some("Graduation"));
        assert_eq!(events[2]["date"].as_str(), Some(""));
        assert_eq!(events[2]["place"].as_str(), Some(""));
        assert_eq!(
            events[2]["role"].as_str(),
            Some("Primary"),
            "an absent role falls back to the Gramps default"
        );
        assert_eq!(events[2]["url"].as_str(), Some("/events/e0002/"));
    }

    #[test]
    fn person_without_events_omits_events_key() {
        let db = sample_db();
        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        // Molly (I0001) has no event refs, so `extra.events` must be absent
        // entirely rather than an empty array.
        let front = frontmatter_of(&g, "content/people/i0001.md");
        let extra = front["extra"].as_table().unwrap();
        assert!(
            !extra.contains_key("events"),
            "person with no events must not emit extra.events"
        );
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

    #[test]
    fn person_page_parents_from_child_of() {
        let db = sample_db();
        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        // Harry is a child in two grandparent families; the parents must
        // dedupe to George + Greta, in father → mother order.
        let front = frontmatter_of(&g, "content/people/i0000.md");
        let parents = front["extra"]["family"]["parents"].as_array().unwrap();
        assert_eq!(parents.len(), 2, "both parents listed exactly once");
        assert_eq!(parents[0]["id"].as_str(), Some("I0100"));
        assert_eq!(parents[0]["label"].as_str(), Some("George Meowser"));
        assert_eq!(parents[0]["url"].as_str(), Some("/people/i0100/"));
        assert_eq!(parents[1]["id"].as_str(), Some("I0101"));
        assert_eq!(parents[1]["label"].as_str(), Some("Greta Meowser"));
        assert_eq!(parents[1]["url"].as_str(), Some("/people/i0101/"));
    }

    #[test]
    fn person_page_siblings_exclude_self_and_dedupe() {
        let db = sample_db();
        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        // Dolly is a sibling in both of Harry's child families; she must
        // appear once, and Harry must not appear as his own sibling.
        let front = frontmatter_of(&g, "content/people/i0000.md");
        let siblings = front["extra"]["family"]["siblings"].as_array().unwrap();
        assert_eq!(siblings.len(), 1, "sibling deduped across two families");
        assert_eq!(siblings[0]["id"].as_str(), Some("I0102"));
        assert_eq!(siblings[0]["label"].as_str(), Some("Dolly Meowser"));
        assert_eq!(siblings[0]["url"].as_str(), Some("/people/i0102/"));
    }

    #[test]
    fn person_page_partners_from_parent_in() {
        let db = sample_db();
        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        // Harry is the father of F0002, so the only partner is Jane.
        let front = frontmatter_of(&g, "content/people/i0000.md");
        let partners = front["extra"]["family"]["partners"].as_array().unwrap();
        assert_eq!(partners.len(), 1, "the other parent only, never self");
        assert_eq!(partners[0]["id"].as_str(), Some("I0103"));
        assert_eq!(partners[0]["label"].as_str(), Some("Jane Furball"));
        assert_eq!(partners[0]["url"].as_str(), Some("/people/i0103/"));
    }

    #[test]
    fn person_page_children_from_parent_in() {
        let db = sample_db();
        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        // Both children of the parent family are listed, linked.
        let front = frontmatter_of(&g, "content/people/i0000.md");
        let children = front["extra"]["family"]["children"].as_array().unwrap();
        assert_eq!(children.len(), 2, "both children listed");
        assert_eq!(children[0]["id"].as_str(), Some("I0104"));
        assert_eq!(children[0]["label"].as_str(), Some("Tom Meowser"));
        assert_eq!(children[0]["url"].as_str(), Some("/people/i0104/"));
        assert_eq!(children[1]["id"].as_str(), Some("I0105"));
        assert_eq!(children[1]["label"].as_str(), Some("Kit Meowser"));
        assert_eq!(children[1]["url"].as_str(), Some("/people/i0105/"));
    }

    #[test]
    fn isolated_person_omits_family() {
        let db = sample_db();
        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        // Molly (I0001) has no child_of or parent_in families.
        let front = frontmatter_of(&g, "content/people/i0001.md");
        let extra = front["extra"].as_table().unwrap();
        assert!(
            !extra.contains_key("family"),
            "person with no families must not emit extra.family"
        );
    }

    #[test]
    fn person_page_sets_portrait_from_first_image_media() {
        let tmp = tempfile::tempdir().unwrap();
        // Both referenced files exist on disk under the source dir; the
        // first media_ref is a non-image PDF and must never qualify for
        // the portrait, even though it would be copied.
        let src_dir = tmp.path().join("source");
        std::fs::create_dir_all(src_dir.join("photos")).unwrap();
        std::fs::write(src_dir.join("scan.pdf"), b"pdf").unwrap();
        std::fs::write(src_dir.join("photos").join("red_cat.png"), b"png").unwrap();
        let source_file = src_dir.join("family.gramps");

        let mut db = GrampsDatabase::new();
        db.people.push(Person {
            handle: "p1".into(),
            gramps_id: "I0000".into(),
            gender: Gender::Male,
            names: vec![Name {
                name_type: None,
                first_name: Some("Red".into()),
                surname: Some("Cat".into()),
                call_name: None,
                suffix: None,
                title: None,
                display_name: "Red Cat".into(),
            }],
            event_refs: vec![],
            child_of: vec![],
            parent_in: vec![],
            note_refs: vec![],
            media_refs: vec!["m1".into(), "m2".into()],
        });
        db.media_objects.push(MediaObject {
            handle: "m1".into(),
            gramps_id: "M0001".into(),
            path: "scan.pdf".into(),
            mime: Some("application/pdf".into()),
            description: None,
            note_refs: vec![],
        });
        db.media_objects.push(MediaObject {
            handle: "m2".into(),
            gramps_id: "M0000".into(),
            path: "photos/red_cat.png".into(),
            mime: Some("image/png".into()),
            description: None,
            note_refs: vec![],
        });

        let (idx, _) = crate::index::build_index(&db);
        let out = tmp.path().join("site");
        let g = Generator::new(&db, &idx, &out).with_source_file(&source_file);

        generate(&g).unwrap();

        // First media_ref is a non-image PDF (exists on disk), second is an
        // image that will be copied: the portrait must be the image one.
        let front = frontmatter_of(&g, "content/people/i0000.md");
        assert_eq!(
            front["extra"]["portrait"].as_str(),
            Some("/media/red_cat.png"),
            "portrait comes from the first image media ref that will be copied"
        );
    }

    #[test]
    fn person_without_media_refs_omits_portrait() {
        let mut db = GrampsDatabase::new();
        db.people.push(Person {
            handle: "p1".into(),
            gramps_id: "I0000".into(),
            gender: Gender::Male,
            names: vec![],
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

        let front = frontmatter_of(&g, "content/people/i0000.md");
        let extra = front["extra"].as_table().unwrap();
        assert!(
            !extra.contains_key("portrait"),
            "person with no media refs must not emit extra.portrait"
        );
    }
}
