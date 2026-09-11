//! Shared helpers for building human-readable labels for object references.
//!
//! Every cross-reference to a Gramps object — in link tables, section index
//! lines, page titles, and property values — is rendered as a human-readable
//! description. This module centralises the per-type description logic so
//! all callers produce consistent labels.

// Helper functions are deliberately created in this module and consumed
// by later steps (steps 2–7). Allow dead code until they are wired up.
#![allow(dead_code)]

use crate::generator::name::display_name;
use crate::index::ResolvedIndex;
use crate::model::{GrampsDatabase, MediaObject, ObjectRef, ObjectType};

/// Collapse whitespace, take the first `max_words` words, append `…` when
/// truncated. Returns `""` for empty / whitespace-only input.
pub(crate) fn note_preview(text: &str, max_words: usize) -> String {
    let collapsed: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        return String::new();
    }
    let words: Vec<&str> = collapsed.split_whitespace().collect();
    let truncated: Vec<&str> = words.iter().take(max_words).copied().collect();
    let mut preview = truncated.join(" ");
    if words.len() > max_words {
        preview.push('\u{2026}'); // …
    }
    preview
}

/// Family description: both parents joined with `" & "`, falling back to
/// one parent, then first named child, then `""`. Unnamed members (whose
/// `display_name` equals their own Gramps ID) are skipped. Father and
/// mother resolving to the same person render once.
pub(crate) fn family_description(
    db: &GrampsDatabase,
    idx: &ResolvedIndex,
    family: &crate::model::Family,
) -> String {
    // Resolve father and mother, producing (index, display_name) pairs for
    // named members only.
    let father = family.father.as_deref().and_then(|h| {
        idx.by_handle(h)
            .filter(|r| r.object_type == ObjectType::Person)
    });
    let mother = family.mother.as_deref().and_then(|h| {
        idx.by_handle(h)
            .filter(|r| r.object_type == ObjectType::Person)
    });

    let father_name = father.map(|r| {
        let person = &db.people[r.index];
        display_name(person)
    });
    let mother_name = mother.map(|r| {
        let person = &db.people[r.index];
        display_name(person)
    });

    // Helper: check if a display name is the person's own ID (unnamed).
    let is_unnamed =
        |name: &str, person_idx: usize| -> bool { name == db.people[person_idx].gramps_id };

    let father_is_named = father
        .zip(father_name)
        .is_some_and(|(r, name)| !is_unnamed(name, r.index));
    let mother_is_named = mother
        .zip(mother_name)
        .is_some_and(|(r, name)| !is_unnamed(name, r.index));

    if father_is_named && mother_is_named {
        let f_name = display_name(&db.people[father.unwrap().index]);
        let m_name = display_name(&db.people[mother.unwrap().index]);
        if f_name == m_name {
            // Same person rendered once.
            return f_name.to_string();
        }
        return format!("{f_name} & {m_name}");
    }

    if father_is_named {
        return display_name(&db.people[father.unwrap().index]).to_string();
    }

    if mother_is_named {
        return display_name(&db.people[mother.unwrap().index]).to_string();
    }

    // Fall back to first named child.
    for child_ref in &family.child_refs {
        if let Some(obj_ref) = idx.by_handle(&child_ref.handle) {
            if obj_ref.object_type != ObjectType::Person {
                continue;
            }
            let person = &db.people[obj_ref.index];
            let name = display_name(person);
            if name != person.gramps_id {
                return name.to_string();
            }
        }
    }

    String::new()
}

/// Media description: `description` when non-empty, else the file name
/// (last path segment), else `""`.
pub(crate) fn media_description(media: &MediaObject) -> String {
    if let Some(desc) = &media.description
        && !desc.is_empty()
    {
        return desc.clone();
    }
    if !media.path.is_empty() {
        // Last path segment — the file name.
        if let Some(file_name) = media
            .path
            .rsplit_once('/')
            .or_else(|| media.path.rsplit_once('\\'))
        {
            return file_name.1.to_string();
        }
        // Single-component path (no separator): the whole path is the
        // file name.
        return media.path.clone();
    }
    String::new()
}

/// Participating people for an event as `(person_index, role)` pairs, in
/// deterministic reverse-link order. Only `ObjectType::Person` references
/// count; each person appears once (deduped by gramps ID). Roles are
/// resolved from the person's own `event_refs` fields, defaulting to
/// `"Primary"`.
pub(crate) fn event_participants(
    db: &GrampsDatabase,
    idx: &ResolvedIndex,
    event_index: usize,
) -> Vec<(usize, String)> {
    let mut seen: Vec<String> = Vec::new();
    let mut participants: Vec<(usize, String)> = Vec::new();

    for (obj_ref, _) in idx.reverse_links(ObjectRef::event(event_index)) {
        if obj_ref.object_type != ObjectType::Person {
            continue;
        }
        let person = &db.people[obj_ref.index];
        if seen.contains(&person.gramps_id) {
            continue;
        }
        seen.push(person.gramps_id.clone());

        // Resolve role from the person's event_refs.
        let role = person
            .event_refs
            .iter()
            .find(|ev| idx.by_handle(&ev.handle) == Some(ObjectRef::event(event_index)))
            .and_then(|ev| ev.role.as_deref())
            .unwrap_or("Primary")
            .to_string();

        participants.push((obj_ref.index, role));
    }

    participants
}

/// Event description: participant-based label with `Primary`-only grouping.
///
/// 1. Primary-role people joined with `" & "`.
/// 2. If non-Primary participants also exist, append `" & N other(s)"`.
/// 3. If no Primary participants, join all participants with `" & "`.
/// 4. If no person participants: event `description` when non-empty,
///    else the bare event type (e.g. `"Graduation"` — never `""`).
pub(crate) fn event_description(
    db: &GrampsDatabase,
    idx: &ResolvedIndex,
    event_index: usize,
    event: &crate::model::Event,
) -> String {
    let participants = event_participants(db, idx, event_index);

    if participants.is_empty() {
        // Fallback: event description or bare type.
        if let Some(desc) = &event.description
            && !desc.is_empty()
        {
            return desc.clone();
        }
        return event.event_type.clone();
    }

    let mut primary_people: Vec<String> = Vec::new();
    let mut non_primary_count = 0usize;

    for (person_idx, role) in &participants {
        let person = &db.people[*person_idx];
        let name = display_name(person).to_string();
        if role == "Primary" {
            primary_people.push(name);
        } else {
            non_primary_count += 1;
        }
    }

    if !primary_people.is_empty() {
        let mut label = primary_people.join(" & ");
        if non_primary_count > 0 {
            let others = if non_primary_count == 1 {
                "1 other".to_string()
            } else {
                format!("{non_primary_count} others")
            };
            label.push_str(&format!(" & {others}"));
        }
        return format!("{} of {}", event.event_type, label);
    }

    // No Primary participants: join all participants.
    let all_names: Vec<String> = participants
        .iter()
        .map(|(person_idx, _)| display_name(&db.people[*person_idx]).to_string())
        .collect();
    format!("{} of {}", event.event_type, all_names.join(" & "))
}

/// Per-type description for an object reference. Returns the human-readable
/// text without any Gramps-ID suffix.
pub(crate) fn object_description(
    db: &GrampsDatabase,
    idx: &ResolvedIndex,
    obj_ref: ObjectRef,
) -> String {
    match obj_ref.object_type {
        ObjectType::Person => {
            let person = &db.people[obj_ref.index];
            display_name(person).to_string()
        }
        ObjectType::Family => {
            let family = &db.families[obj_ref.index];
            family_description(db, idx, family)
        }
        ObjectType::Event => {
            let event = &db.events[obj_ref.index];
            event_description(db, idx, obj_ref.index, event)
        }
        ObjectType::Place => db.places[obj_ref.index].name.clone(),
        ObjectType::Source => db.sources[obj_ref.index].title.clone(),
        ObjectType::Media => {
            let media = &db.media_objects[obj_ref.index];
            media_description(media)
        }
        ObjectType::Repository => db.repositories[obj_ref.index].name.clone(),
        ObjectType::Note => {
            let note = &db.notes[obj_ref.index];
            note_preview(&note.text, 12)
        }
    }
}

/// Link label for an object reference: `"<description> (<gramps_id>)"`,
/// or the bare Gramps ID when the description is empty or equals the ID
/// (avoids `I0000 (I0000)` duplication).
pub(crate) fn link_label(db: &GrampsDatabase, idx: &ResolvedIndex, obj_ref: ObjectRef) -> String {
    let description = object_description(db, idx, obj_ref);
    let gramps_id = db.gramps_id(obj_ref);
    if description.is_empty() || description == gramps_id {
        gramps_id.to_string()
    } else {
        format!("{description} ({gramps_id})")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{
        ChildRef, Event, EventRef, Family, Gender, GrampsDatabase, MediaObject, Name, Note,
        ObjectRef, Person, Place,
    };

    // -----------------------------------------------------------------------
    // note_preview tests
    // -----------------------------------------------------------------------

    #[test]
    fn note_preview_shorter_than_max_renders_verbatim_no_ellipsis() {
        let text = "Short note.";
        let preview = note_preview(text, 12);
        assert_eq!(preview, "Short note.");
    }

    #[test]
    fn note_preview_exactly_max_words_renders_verbatim_no_ellipsis() {
        let text = "one two three four five six seven eight nine ten eleven twelve";
        let preview = note_preview(text, 12);
        assert_eq!(
            preview,
            "one two three four five six seven eight nine ten eleven twelve"
        );
    }

    #[test]
    fn note_preview_longer_than_max_truncates_with_ellipsis() {
        let text = "one two three four five six seven eight nine ten eleven twelve thirteen";
        let preview = note_preview(text, 12);
        assert_eq!(
            preview,
            "one two three four five six seven eight nine ten eleven twelve\u{2026}"
        );
    }

    #[test]
    fn note_preview_collapses_whitespace() {
        let text = "Hello    world\n\n\nspan.\n\n  ";
        let preview = note_preview(text, 12);
        assert_eq!(preview, "Hello world span.");
    }

    #[test]
    fn note_preview_empty_text_returns_empty_string() {
        assert_eq!(note_preview("", 12), "");
        assert_eq!(note_preview("   ", 12), "");
        assert_eq!(note_preview("\n\t\n", 12), "");
    }

    // -----------------------------------------------------------------------
    // family_description tests
    // -----------------------------------------------------------------------

    /// Build a small db with:
    /// - I0000: Harry Meowser (named)
    /// - I0001: unnamed (no names, display = "I0001")
    /// - I0002: Jane Meowser (named)
    /// - I0003: Kitty Meowser (named, child)
    fn family_db() -> GrampsDatabase {
        let mut db = GrampsDatabase::new();
        db.people.push(Person {
            handle: "p_h".into(),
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
            event_refs: vec![],
            child_of: vec![],
            parent_in: vec![],
            note_refs: vec![],
            media_refs: vec![],
        });
        db.people.push(Person {
            handle: "p_u".into(),
            gramps_id: "I0001".into(),
            gender: Gender::Unknown,
            names: vec![],
            event_refs: vec![],
            child_of: vec![],
            parent_in: vec![],
            note_refs: vec![],
            media_refs: vec![],
        });
        db.people.push(Person {
            handle: "p_j".into(),
            gramps_id: "I0002".into(),
            gender: Gender::Female,
            names: vec![Name {
                name_type: None,
                first_name: Some("Jane".into()),
                surname: Some("Meowser".into()),
                call_name: None,
                suffix: None,
                title: None,
                display_name: "Jane Meowser".into(),
            }],
            event_refs: vec![],
            child_of: vec![],
            parent_in: vec![],
            note_refs: vec![],
            media_refs: vec![],
        });
        db.people.push(Person {
            handle: "p_k".into(),
            gramps_id: "I0003".into(),
            gender: Gender::Female,
            names: vec![Name {
                name_type: None,
                first_name: Some("Kitty".into()),
                surname: Some("Meowser".into()),
                call_name: None,
                suffix: None,
                title: None,
                display_name: "Kitty Meowser".into(),
            }],
            event_refs: vec![],
            child_of: vec![],
            parent_in: vec![],
            note_refs: vec![],
            media_refs: vec![],
        });
        db
    }

    #[test]
    fn family_description_both_parents_named() {
        let db = family_db();
        let (idx, _) = crate::index::build_index(&db);
        let family = Family {
            handle: "f1".into(),
            gramps_id: "F0000".into(),
            rel_type: "Married".into(),
            father: Some("p_h".into()),
            mother: Some("p_j".into()),
            child_refs: vec![],
            event_refs: vec![],
            note_refs: vec![],
            media_refs: vec![],
        };
        assert_eq!(
            family_description(&db, &idx, &family),
            "Harry Meowser & Jane Meowser"
        );
    }

    #[test]
    fn family_description_one_parent_named() {
        let db = family_db();
        let (idx, _) = crate::index::build_index(&db);
        let family = Family {
            handle: "f1".into(),
            gramps_id: "F0000".into(),
            rel_type: "Married".into(),
            father: Some("p_h".into()),
            mother: Some("p_u".into()), // unnamed
            child_refs: vec![],
            event_refs: vec![],
            note_refs: vec![],
            media_refs: vec![],
        };
        assert_eq!(family_description(&db, &idx, &family), "Harry Meowser");
    }

    #[test]
    fn family_description_no_named_parents_falls_back_to_child() {
        let db = family_db();
        let (idx, _) = crate::index::build_index(&db);
        let family = Family {
            handle: "f1".into(),
            gramps_id: "F0000".into(),
            rel_type: "Married".into(),
            father: Some("p_u".into()), // unnamed
            mother: None,
            child_refs: vec![ChildRef {
                handle: "p_k".into(),
                father_rel: None,
                mother_rel: None,
            }],
            event_refs: vec![],
            note_refs: vec![],
            media_refs: vec![],
        };
        assert_eq!(family_description(&db, &idx, &family), "Kitty Meowser");
    }

    #[test]
    fn family_description_no_named_member_returns_empty() {
        let mut db = family_db();
        // All people are unnamed for this test (clear names).
        for person in &mut db.people {
            person.names.clear();
        }
        let (idx, _) = crate::index::build_index(&db);
        let family = Family {
            handle: "f1".into(),
            gramps_id: "F0000".into(),
            rel_type: "Married".into(),
            father: Some("p_h".into()),
            mother: Some("p_j".into()),
            child_refs: vec![ChildRef {
                handle: "p_k".into(),
                father_rel: None,
                mother_rel: None,
            }],
            event_refs: vec![],
            note_refs: vec![],
            media_refs: vec![],
        };
        assert_eq!(family_description(&db, &idx, &family), "");
    }

    #[test]
    fn family_description_father_equals_mother_renders_once() {
        let db = family_db();
        let (idx, _) = crate::index::build_index(&db);
        let family = Family {
            handle: "f1".into(),
            gramps_id: "F0000".into(),
            rel_type: "Married".into(),
            father: Some("p_h".into()),
            mother: Some("p_h".into()), // same person
            child_refs: vec![],
            event_refs: vec![],
            note_refs: vec![],
            media_refs: vec![],
        };
        assert_eq!(family_description(&db, &idx, &family), "Harry Meowser");
    }

    // -----------------------------------------------------------------------
    // media_description tests
    // -----------------------------------------------------------------------

    #[test]
    fn media_description_returns_description_when_present() {
        let media = MediaObject {
            handle: "m1".into(),
            gramps_id: "M0000".into(),
            path: "photos/harry.jpg".into(),
            mime: None,
            description: Some("Portrait of Harry".into()),
            note_refs: vec![],
        };
        assert_eq!(media_description(&media), "Portrait of Harry");
    }

    #[test]
    fn media_description_falls_back_to_file_name() {
        let media = MediaObject {
            handle: "m1".into(),
            gramps_id: "M0000".into(),
            path: "photos/harry.jpg".into(),
            mime: None,
            description: None,
            note_refs: vec![],
        };
        assert_eq!(media_description(&media), "harry.jpg");
    }

    #[test]
    fn media_description_uses_path_when_no_slash() {
        let media = MediaObject {
            handle: "m1".into(),
            gramps_id: "M0000".into(),
            path: "scan.pdf".into(),
            mime: None,
            description: None,
            note_refs: vec![],
        };
        assert_eq!(media_description(&media), "scan.pdf");
    }

    #[test]
    fn media_description_empty_path_and_no_description_returns_empty() {
        let media = MediaObject {
            handle: "m1".into(),
            gramps_id: "M0000".into(),
            path: "".into(),
            mime: None,
            description: None,
            note_refs: vec![],
        };
        assert_eq!(media_description(&media), "");
    }

    #[test]
    fn media_description_empty_description_uses_file_name() {
        let media = MediaObject {
            handle: "m1".into(),
            gramps_id: "M0000".into(),
            path: "portrait.jpg".into(),
            mime: None,
            description: Some("".into()),
            note_refs: vec![],
        };
        assert_eq!(media_description(&media), "portrait.jpg");
    }

    // -----------------------------------------------------------------------
    // event_participants tests
    // -----------------------------------------------------------------------

    /// Build a db with:
    /// - E0000: Birth, with Harry (Primary) and Anna (Family)
    /// - E0001: Marriage, with Harry (Primary) and John (Witness)
    fn event_participant_db() -> GrampsDatabase {
        let mut db = GrampsDatabase::new();

        db.people.push(Person {
            handle: "p_h".into(),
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
                    handle: "e_birth".into(),
                    role: Some("Primary".into()),
                },
                EventRef {
                    handle: "e_marriage".into(),
                    role: Some("Primary".into()),
                },
            ],
            child_of: vec![],
            parent_in: vec![],
            note_refs: vec![],
            media_refs: vec![],
        });
        db.people.push(Person {
            handle: "p_a".into(),
            gramps_id: "I0001".into(),
            gender: Gender::Female,
            names: vec![Name {
                name_type: None,
                first_name: Some("Anna".into()),
                surname: Some("Powers".into()),
                call_name: None,
                suffix: None,
                title: None,
                display_name: "Anna Powers".into(),
            }],
            event_refs: vec![EventRef {
                handle: "e_birth".into(),
                role: Some("Family".into()),
            }],
            child_of: vec![],
            parent_in: vec![],
            note_refs: vec![],
            media_refs: vec![],
        });
        db.people.push(Person {
            handle: "p_j".into(),
            gramps_id: "I0002".into(),
            gender: Gender::Male,
            names: vec![Name {
                name_type: None,
                first_name: Some("John".into()),
                surname: Some("Smith".into()),
                call_name: None,
                suffix: None,
                title: None,
                display_name: "John Smith".into(),
            }],
            event_refs: vec![EventRef {
                handle: "e_marriage".into(),
                role: Some("Witness".into()),
            }],
            child_of: vec![],
            parent_in: vec![],
            note_refs: vec![],
            media_refs: vec![],
        });

        db.events.push(Event {
            handle: "e_birth".into(),
            gramps_id: "E0000".into(),
            event_type: "Birth".into(),
            date: None,
            place: None,
            description: None,
            note_refs: vec![],
            media_refs: vec![],
        });
        db.events.push(Event {
            handle: "e_marriage".into(),
            gramps_id: "E0001".into(),
            event_type: "Marriage".into(),
            date: None,
            place: None,
            description: None,
            note_refs: vec![],
            media_refs: vec![],
        });

        db
    }

    #[test]
    fn event_participants_returns_person_indices_and_roles() {
        let db = event_participant_db();
        let (idx, _) = crate::index::build_index(&db);

        // Birth event: Harry (index 0, Primary) and Anna (index 1, Family).
        let participants = event_participants(&db, &idx, 0);
        assert_eq!(participants.len(), 2);
        assert!(participants.contains(&(0, "Primary".to_string())));
        assert!(participants.contains(&(1, "Family".to_string())));
    }

    #[test]
    fn event_participants_dedupes_by_gramps_id() {
        let mut db = event_participant_db();
        // Give Anna a second reference to the Birth event via a family
        // object — duplicates should be filtered.
        db.families.push(Family {
            handle: "f1".into(),
            gramps_id: "F0000".into(),
            rel_type: "Married".into(),
            father: None,
            mother: Some("p_a".into()),
            child_refs: vec![],
            event_refs: vec![EventRef {
                handle: "e_birth".into(),
                role: Some("Family".into()),
            }],
            note_refs: vec![],
            media_refs: vec![],
        });

        let (idx, _) = crate::index::build_index(&db);
        let participants = event_participants(&db, &idx, 0);
        // Anna (I0001) appears only once despite multiple reverse links.
        let anna_entries: Vec<_> = participants.iter().filter(|(i, _)| *i == 1).collect();
        assert_eq!(anna_entries.len(), 1);
    }

    #[test]
    fn event_participants_skips_non_person_references() {
        let mut db = event_participant_db();
        // Add a family that references the Birth event — should be ignored.
        db.families.push(Family {
            handle: "f1".into(),
            gramps_id: "F0000".into(),
            rel_type: "Married".into(),
            father: None,
            mother: None,
            child_refs: vec![],
            event_refs: vec![EventRef {
                handle: "e_birth".into(),
                role: Some("Family".into()),
            }],
            note_refs: vec![],
            media_refs: vec![],
        });

        let (idx, _) = crate::index::build_index(&db);
        let participants = event_participants(&db, &idx, 0);
        // Only Harry and Anna — the family is not a person.
        assert_eq!(participants.len(), 2);
    }

    #[test]
    fn event_participants_defaults_to_primary_when_role_missing() {
        let mut db = GrampsDatabase::new();
        db.people.push(Person {
            handle: "p1".into(),
            gramps_id: "I0000".into(),
            gender: Gender::Male,
            names: vec![Name {
                name_type: None,
                first_name: Some("Test".into()),
                surname: Some("User".into()),
                call_name: None,
                suffix: None,
                title: None,
                display_name: "Test User".into(),
            }],
            event_refs: vec![EventRef {
                handle: "e1".into(),
                role: None, // no role → defaults to "Primary"
            }],
            child_of: vec![],
            parent_in: vec![],
            note_refs: vec![],
            media_refs: vec![],
        });
        db.events.push(Event {
            handle: "e1".into(),
            gramps_id: "E0000".into(),
            event_type: "Birth".into(),
            date: None,
            place: None,
            description: None,
            note_refs: vec![],
            media_refs: vec![],
        });
        let (idx, _) = crate::index::build_index(&db);
        let participants = event_participants(&db, &idx, 0);
        assert_eq!(participants, vec![(0, "Primary".to_string())]);
    }

    // -----------------------------------------------------------------------
    // event_description tests
    // -----------------------------------------------------------------------

    fn event_description_db() -> GrampsDatabase {
        let mut db = GrampsDatabase::new();

        // Person 0: Harry (Primary for events 0 and 1, no role for 2)
        db.people.push(Person {
            handle: "p_h".into(),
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
                    handle: "e0".into(),
                    role: Some("Primary".into()),
                },
                EventRef {
                    handle: "e1".into(),
                    role: Some("Primary".into()),
                },
            ],
            child_of: vec![],
            parent_in: vec![],
            note_refs: vec![],
            media_refs: vec![],
        });
        // Person 1: Jane (Family for event 2, the marriage)
        db.people.push(Person {
            handle: "p_j".into(),
            gramps_id: "I0001".into(),
            gender: Gender::Female,
            names: vec![Name {
                name_type: None,
                first_name: Some("Jane".into()),
                surname: Some("Meowser".into()),
                call_name: None,
                suffix: None,
                title: None,
                display_name: "Jane Meowser".into(),
            }],
            event_refs: vec![EventRef {
                handle: "e2".into(),
                role: Some("Family".into()),
            }],
            child_of: vec![],
            parent_in: vec![],
            note_refs: vec![],
            media_refs: vec![],
        });
        // Person 2: Luna (Witness for event 1)
        db.people.push(Person {
            handle: "p_l".into(),
            gramps_id: "I0002".into(),
            gender: Gender::Female,
            names: vec![Name {
                name_type: None,
                first_name: Some("Luna".into()),
                surname: Some("Furball".into()),
                call_name: None,
                suffix: None,
                title: None,
                display_name: "Luna Furball".into(),
            }],
            event_refs: vec![EventRef {
                handle: "e1".into(),
                role: Some("Witness".into()),
            }],
            child_of: vec![],
            parent_in: vec![],
            note_refs: vec![],
            media_refs: vec![],
        });

        // Event 0: Birth — Harry (Primary) only
        db.events.push(Event {
            handle: "e0".into(),
            gramps_id: "E0000".into(),
            event_type: "Birth".into(),
            date: None,
            place: None,
            description: Some("Birth of Harry Meowser".into()),
            note_refs: vec![],
            media_refs: vec![],
        });
        // Event 1: Marriage — Harry (Primary) and Luna (Witness)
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
        // Event 2: Marriage — Jane (Family, not Primary) only
        db.events.push(Event {
            handle: "e2".into(),
            gramps_id: "E0002".into(),
            event_type: "Marriage".into(),
            date: None,
            place: None,
            description: None,
            note_refs: vec![],
            media_refs: vec![],
        });
        // Event 3: Graduation — no participants, no description
        db.events.push(Event {
            handle: "e3".into(),
            gramps_id: "E0003".into(),
            event_type: "Graduation".into(),
            date: None,
            place: None,
            description: None,
            note_refs: vec![],
            media_refs: vec![],
        });

        db
    }

    #[test]
    fn event_description_primary_participant_only() {
        let db = event_description_db();
        let (idx, _) = crate::index::build_index(&db);
        // Event 0: Birth — Harry (Primary) only
        let desc = event_description(&db, &idx, 0, &db.events[0]);
        assert_eq!(desc, "Birth of Harry Meowser");
    }

    #[test]
    fn event_description_primary_plus_non_primary_appends_other_count() {
        let db = event_description_db();
        let (idx, _) = crate::index::build_index(&db);
        // Event 1: Marriage — Harry (Primary) + Luna (Witness) → "1 other"
        let desc = event_description(&db, &idx, 1, &db.events[1]);
        assert_eq!(desc, "Marriage of Harry Meowser & 1 other");
    }

    #[test]
    fn event_description_no_primary_falls_back_to_all_participants() {
        let db = event_description_db();
        let (idx, _) = crate::index::build_index(&db);
        // Event 2: Marriage — Jane (Family, not Primary) only → all participants
        let desc = event_description(&db, &idx, 2, &db.events[2]);
        assert_eq!(desc, "Marriage of Jane Meowser");
    }

    #[test]
    fn event_description_no_participants_falls_back_to_description() {
        let db = event_description_db();
        let (idx, _) = crate::index::build_index(&db);
        // Event 3: Graduation — no participants, no description → bare type
        let desc = event_description(&db, &idx, 3, &db.events[3]);
        assert_eq!(desc, "Graduation");
    }

    #[test]
    fn event_description_no_participants_uses_description_when_present() {
        let mut db = event_description_db();
        // Remove all people so event 0 has no participants.
        db.people.clear();
        let (idx, _) = crate::index::build_index(&db);
        let desc = event_description(&db, &idx, 0, &db.events[0]);
        assert_eq!(desc, "Birth of Harry Meowser");
    }

    // -----------------------------------------------------------------------
    // object_description tests
    // -----------------------------------------------------------------------

    #[test]
    fn object_description_person_uses_display_name() {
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
            event_refs: vec![],
            child_of: vec![],
            parent_in: vec![],
            note_refs: vec![],
            media_refs: vec![],
        });
        let (idx, _) = crate::index::build_index(&db);
        assert_eq!(
            object_description(&db, &idx, ObjectRef::person(0)),
            "Harry Meowser"
        );
    }

    #[test]
    fn object_description_place_uses_name() {
        let mut db = GrampsDatabase::new();
        db.places.push(Place {
            handle: "pl1".into(),
            gramps_id: "P0000".into(),
            place_type: None,
            name: "Whiskerton".into(),
            parent: None,
            note_refs: vec![],
            media_refs: vec![],
        });
        let (idx, _) = crate::index::build_index(&db);
        assert_eq!(
            object_description(&db, &idx, ObjectRef::place(0)),
            "Whiskerton"
        );
    }

    #[test]
    fn object_description_source_uses_title() {
        let mut db = GrampsDatabase::new();
        db.sources.push(crate::model::Source {
            handle: "s1".into(),
            gramps_id: "S0000".into(),
            title: "Meowser Family Bible".into(),
            author: None,
            publication_info: None,
            abbreviation: None,
            repository: None,
            note_refs: vec![],
            media_refs: vec![],
        });
        let (idx, _) = crate::index::build_index(&db);
        assert_eq!(
            object_description(&db, &idx, ObjectRef::source(0)),
            "Meowser Family Bible"
        );
    }

    #[test]
    fn object_description_repository_uses_name() {
        let mut db = GrampsDatabase::new();
        db.repositories.push(crate::model::Repository {
            handle: "r1".into(),
            gramps_id: "R0000".into(),
            name: "Whiskerton Historical Archive".into(),
            repo_type: None,
            address: None,
            url: None,
            note_refs: vec![],
        });
        let (idx, _) = crate::index::build_index(&db);
        assert_eq!(
            object_description(&db, &idx, ObjectRef::repository(0)),
            "Whiskerton Historical Archive"
        );
    }

    #[test]
    fn object_description_note_uses_preview() {
        let mut db = GrampsDatabase::new();
        db.notes.push(Note {
            handle: "n1".into(),
            gramps_id: "N0000".into(),
            note_type: "General".into(),
            text: "This is a biographical note about Harry Meowser.".into(),
        });
        let (idx, _) = crate::index::build_index(&db);
        assert_eq!(
            object_description(&db, &idx, ObjectRef::note(0)),
            "This is a biographical note about Harry Meowser."
        );
    }

    // -----------------------------------------------------------------------
    // link_label tests
    // -----------------------------------------------------------------------

    #[test]
    fn link_label_formats_description_with_id() {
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
            event_refs: vec![],
            child_of: vec![],
            parent_in: vec![],
            note_refs: vec![],
            media_refs: vec![],
        });
        let (idx, _) = crate::index::build_index(&db);
        assert_eq!(
            link_label(&db, &idx, ObjectRef::person(0)),
            "Harry Meowser (I0000)"
        );
    }

    #[test]
    fn link_label_returns_bare_id_when_description_empty() {
        let mut db = GrampsDatabase::new();
        db.places.push(Place {
            handle: "pl1".into(),
            gramps_id: "P0000".into(),
            place_type: None,
            name: "".into(), // empty name
            parent: None,
            note_refs: vec![],
            media_refs: vec![],
        });
        let (idx, _) = crate::index::build_index(&db);
        assert_eq!(link_label(&db, &idx, ObjectRef::place(0)), "P0000");
    }

    #[test]
    fn link_label_returns_bare_id_when_description_equals_id() {
        let mut db = GrampsDatabase::new();
        db.people.push(Person {
            handle: "p1".into(),
            gramps_id: "I0000".into(),
            gender: Gender::Male,
            names: vec![], // no names → display_name returns "I0000"
            event_refs: vec![],
            child_of: vec![],
            parent_in: vec![],
            note_refs: vec![],
            media_refs: vec![],
        });
        let (idx, _) = crate::index::build_index(&db);
        // Description equals ID ("I0000") → bare ID, no "I0000 (I0000)".
        assert_eq!(link_label(&db, &idx, ObjectRef::person(0)), "I0000");
    }
}
