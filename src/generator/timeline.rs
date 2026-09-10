//! Site-wide chronology: `content/timeline/_index.md`.
//!
//! Gives the whole dataset a chronological view: one bullet per event in
//! date order, mirroring the events section's `(year ?? inf, gramps_id)`
//! sort. Each bullet shows the event's date, type and place, then the
//! people who participate in it with their roles, resolved through the
//! reverse-link index to the shared `preferred_name` display helper (Step
//! 6) — never the raw gramps-ID labels the link index carries by design.
//!
//! The date shown is the *raw* string: only `year` is derivable from a
//! Gramps date, `MM-DD` is not, so a fabricated "YYYY-MM-DD" would mislead
//! for partial or free-text dates. When the date survived only via
//! `<syear>` (empty raw string), the year is displayed instead — the same
//! rule as `event_date_display()` in `person.rs`.

use crate::error::Error;
use crate::generator::Generator;
use crate::generator::name::display_name;
use crate::model::{Event, ObjectRef, ObjectType, Person};

/// Sort key: date.year (None sorts last), then gramps_id — identical to
/// the events section index ordering.
fn sort_key(event: &Event) -> (i32, String) {
    (
        event.date.as_ref().and_then(|d| d.year).unwrap_or(i32::MAX),
        event.gramps_id.to_lowercase(),
    )
}

/// The date shown on a timeline bullet: the raw date string, or the
/// derived year when the date survived only via `<syear>` (empty raw), or
/// empty. Mirrors `event_date_display()` in `person.rs`.
fn date_display(event: &Event) -> String {
    match &event.date {
        Some(date) if !date.raw.is_empty() => date.raw.clone(),
        Some(date) => date.year.map(|year| year.to_string()).unwrap_or_default(),
        None => String::new(),
    }
}

/// The place name for an event, or empty when the handle is dangling.
fn place_name(g: &Generator, event: &Event) -> String {
    event
        .place
        .as_deref()
        .and_then(|handle| g.idx.by_handle(handle))
        .map(|obj_ref| g.db.places[obj_ref.index].name.clone())
        .unwrap_or_default()
}

/// The role this person plays in the event: taken from the person's
/// matching `event_ref`, defaulting to Gramps's "Primary" when absent —
/// the same default the person-page life-event rows use.
fn role_for(g: &Generator, person: &Person, event_index: usize) -> String {
    for event_ref in &person.event_refs {
        if g.idx.by_handle(&event_ref.handle) == Some(ObjectRef::event(event_index)) {
            return event_ref.role.as_deref().unwrap_or("Primary").to_string();
        }
    }
    "Primary".to_string()
}

/// Participating people for an event as `Name (Role)` strings, in the
/// deterministic reverse-link order: only `ObjectType::Person` references
/// count (families and other objects are not participants), each person
/// appears once (deduped by gramps ID), and labels come from the shared
/// `preferred_name` helper rather than the raw gramps-ID link labels.
fn people_with_roles(g: &Generator, event_index: usize) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    let mut people: Vec<String> = Vec::new();
    for (obj_ref, _) in g.idx.reverse_links(ObjectRef::event(event_index)) {
        if obj_ref.object_type != ObjectType::Person {
            continue;
        }
        let person = &g.db.people[obj_ref.index];
        if seen.contains(&person.gramps_id) {
            continue;
        }
        seen.push(person.gramps_id.clone());
        people.push(format!(
            "{} ({})",
            display_name(person),
            role_for(g, person, event_index)
        ));
    }
    people
}

/// Generate `content/timeline/_index.md`: one bullet per event in
/// chronological order.
pub fn generate(g: &Generator) -> Result<(), Error> {
    let mut sorted: Vec<(usize, &Event)> = g.db.events.iter().enumerate().collect();
    sorted.sort_by(|a, b| sort_key(a.1).cmp(&sort_key(b.1)));

    let mut body = String::new();
    for (index, event) in &sorted {
        let date = date_display(event);
        let place = place_name(g, event);
        let people = people_with_roles(g, *index);

        // `**<raw date>** EventType — Place: Person (Role), ...`; absent
        // pieces (undated events, placeless events, no participants) are
        // omitted rather than left as stray separators.
        let mut bullet = String::from("- ");
        if !date.is_empty() {
            bullet.push_str(&format!("**{date}** "));
        }
        bullet.push_str(&event.event_type);
        if !place.is_empty() {
            bullet.push_str(&format!(" — {place}"));
        }
        if !people.is_empty() {
            bullet.push_str(&format!(": {}", people.join(", ")));
        }
        body.push_str(&bullet);
        body.push('\n');
    }

    let path = g
        .output_dir
        .join("content")
        .join("timeline")
        .join("_index.md");
    g.write_page(&path, "Timeline", "section.html", None, &body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generator::Generator;
    use crate::model::{
        DateVal, Event, EventRef, Family, Gender, GrampsDatabase, Name, Person, Place,
    };

    /// A small database with dated, `<syear>`-only, and undated events
    /// linked to people. Anna (I0001) carries a Birth Name plus a Married
    /// Name so the bullets must render the *preferred* name, never the raw
    /// gramps ID or the later Married Name.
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
                    handle: "e4".into(),
                    role: Some("Witness".into()),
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
            names: vec![
                Name {
                    name_type: Some("Birth Name".into()),
                    first_name: Some("Anna".into()),
                    surname: Some("Powers".into()),
                    call_name: None,
                    suffix: None,
                    title: None,
                    display_name: "Anna Powers".into(),
                },
                Name {
                    name_type: Some("Married Name".into()),
                    first_name: Some("Anna".into()),
                    surname: Some("Furball".into()),
                    call_name: None,
                    suffix: None,
                    title: None,
                    display_name: "Anna Furball".into(),
                },
            ],
            event_refs: vec![EventRef {
                handle: "e1".into(),
                role: Some("Family".into()),
            }],
            child_of: vec![],
            parent_in: vec![],
            note_refs: vec![],
            media_refs: vec![],
        });

        // A family referencing the Birth event via its own event_ref: not a
        // person, so it must never appear as a participant.
        db.families.push(Family {
            handle: "f1".into(),
            gramps_id: "F0000".into(),
            rel_type: "Married".into(),
            father: None,
            mother: None,
            child_refs: vec![],
            event_refs: vec![EventRef {
                handle: "e1".into(),
                role: Some("Family".into()),
            }],
            note_refs: vec![],
            media_refs: vec![],
        });

        // Birth (1938) in Meowville, referenced by Harry and Anna.
        db.events.push(Event {
            handle: "e1".into(),
            gramps_id: "E0001".into(),
            event_type: "Birth".into(),
            date: Some(DateVal {
                raw: "1938-04-01".into(),
                year: Some(1938),
            }),
            place: Some("pl1".into()),
            description: None,
            note_refs: vec![],
            media_refs: vec![],
        });
        // Birth with no raw date — the `Heyear`-only year must display.
        db.events.push(Event {
            handle: "e2".into(),
            gramps_id: "E0003".into(),
            event_type: "Birth".into(),
            date: Some(DateVal {
                raw: "".into(),
                year: Some(1950),
            }),
            place: None,
            description: None,
            note_refs: vec![],
            media_refs: vec![],
        });
        // Birth (2000).
        db.events.push(Event {
            handle: "e3".into(),
            gramps_id: "E0002".into(),
            event_type: "Birth".into(),
            date: Some(DateVal {
                raw: "2000-03-03".into(),
                year: Some(2000),
            }),
            place: None,
            description: None,
            note_refs: vec![],
            media_refs: vec![],
        });
        // Death (2020).
        db.events.push(Event {
            handle: "e4".into(),
            gramps_id: "E0000".into(),
            event_type: "Death".into(),
            date: Some(DateVal {
                raw: "2020-11-11".into(),
                year: Some(2020),
            }),
            place: None,
            description: None,
            note_refs: vec![],
            media_refs: vec![],
        });
        // Undated marriage sorts last.
        db.events.push(Event {
            handle: "e5".into(),
            gramps_id: "E0004".into(),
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
            place_type: None,
            name: "Meowville".into(),
            parent: None,
            note_refs: vec![],
            media_refs: vec![],
        });

        db
    }

    /// The markdown body of the generated timeline page.
    fn timeline_body(g: &Generator) -> String {
        let raw = std::fs::read_to_string(g.output_dir.join("content/timeline/_index.md")).unwrap();
        raw.split_once("\n+++\n").unwrap().1.to_string()
    }

    #[test]
    fn timeline_orders_events_chronologically() {
        let db = sample_db();
        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        let body = timeline_body(&g);
        let lines: Vec<&str> = body.lines().collect();
        assert_eq!(lines.len(), 5, "one bullet per event");
        assert!(
            lines[0].contains("**1938-04-01** Birth"),
            "first is the 1938 birth, got: {}",
            lines[0]
        );
        assert!(
            lines[1].contains("**1950** Birth"),
            "syear-only year displays, got: {}",
            lines[1]
        );
        assert!(
            lines[2].contains("**2000-03-03** Birth"),
            "second birth sorts by year, got: {}",
            lines[2]
        );
        assert!(
            lines[3].contains("**2020-11-11** Death"),
            "death (2020) sorts after the births (1938–2000), got: {}",
            lines[3]
        );
        assert!(
            lines[4].contains("Marriage"),
            "undated event sorts last, got: {}",
            lines[4]
        );
    }

    #[test]
    fn timeline_lists_people_per_event_with_roles() {
        let db = sample_db();
        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        // The 1938 birth names both participants via their preferred names
        // (Anna Powers, not the raw ID or her Married Name) with their
        // roles; the family's event_ref adds no participant.
        let body = timeline_body(&g);
        let lines: Vec<&str> = body.lines().collect();
        assert_eq!(
            lines[0],
            "- **1938-04-01** Birth — Meowville: Harry Meowser (Primary), Anna Powers (Family)",
            "participants are people only, labeled by preferred name"
        );
        // Harry's death bullet carries his Witness role.
        assert_eq!(lines[3], "- **2020-11-11** Death: Harry Meowser (Witness)");
    }

    #[test]
    fn timeline_handles_empty_and_undated() {
        // An empty database still gets a valid timeline page with no bullets.
        let db = GrampsDatabase::new();
        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        let path = tmp.path().join("content/timeline/_index.md");
        let raw = std::fs::read_to_string(&path).unwrap();
        let front = crate::generator::parse_frontmatter(&path).unwrap();
        assert_eq!(front["title"].as_str(), Some("Timeline"));
        assert_eq!(front["template"].as_str(), Some("section.html"));
        let body = raw.split_once("\n+++\n").unwrap().1;
        assert_eq!(body, "", "empty database must produce no bullets");

        // Undated events sort last, after the dated ones.
        let mut db = GrampsDatabase::new();
        db.events.push(Event {
            handle: "e1".into(),
            gramps_id: "E0001".into(),
            event_type: "Marriage".into(),
            date: None,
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
                raw: "2000-03-03".into(),
                year: Some(2000),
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

        let body = timeline_body(&g);
        let lines: Vec<&str> = body.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(
            lines[0].contains("Birth"),
            "dated event sorts first, got: {}",
            lines[0]
        );
        assert!(
            lines[1].contains("Marriage"),
            "undated event sorts last, got: {}",
            lines[1]
        );
    }
}
