use std::collections::HashMap;

use crate::model::{GrampsDatabase, ObjectRef};

/// A warning about a dangling cross-reference or other non-fatal issue.
/// Dangling references are logged and excluded from the link maps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexWarning {
    /// The object that holds the dangling reference.
    pub source: ObjectRef,
    /// The handle that could not be resolved.
    pub missing_handle: String,
    /// Where the reference appeared, e.g. "event_ref", "child_of".
    pub context: String,
}

/// Resolved cross-reference maps over a `GrampsDatabase`.
///
/// - `by_handle` maps every object handle to its stable `ObjectRef`.
/// - `forward` maps a source object to its outgoing links as
///   `(target, relationship_label)` pairs.
/// - `reverse` maps a target object to the objects that link to it as
///   `(source, relationship_label)` pairs — the exact inversion of `forward`.
#[derive(Debug, Clone)]
pub struct ResolvedIndex {
    by_handle: HashMap<String, ObjectRef>,
    forward: HashMap<ObjectRef, Vec<(ObjectRef, String)>>,
    reverse: HashMap<ObjectRef, Vec<(ObjectRef, String)>>,
}

impl ResolvedIndex {
    /// Look up the `ObjectRef` for a handle, if it exists.
    pub fn by_handle(&self, handle: &str) -> Option<ObjectRef> {
        self.by_handle.get(handle).copied()
    }

    /// Outgoing links for `r` as `(target, relationship_label)` pairs.
    pub fn forward_links(&self, r: ObjectRef) -> &[(ObjectRef, String)] {
        self.forward.get(&r).map(|v| v.as_slice()).unwrap_or(&[])
    }

    /// Incoming links for `r` as `(source, relationship_label)` pairs.
    pub fn reverse_links(&self, r: ObjectRef) -> &[(ObjectRef, String)] {
        self.reverse.get(&r).map(|v| v.as_slice()).unwrap_or(&[])
    }
}

/// Build the cross-reference index for a database.
///
/// Every handle is registered in `by_handle`, then every cross-reference
/// field on every object is resolved through it. Resolved references become
/// `(source, target, label)` entries in `forward`; unresolved ones become
/// `IndexWarning`s and are excluded from the maps. `reverse` is the exact
/// inversion of `forward`.
pub fn build_index(db: &GrampsDatabase) -> (ResolvedIndex, Vec<IndexWarning>) {
    let mut by_handle: HashMap<String, ObjectRef> = HashMap::new();

    for (index, obj) in db.people.iter().enumerate() {
        by_handle.insert(obj.handle.clone(), ObjectRef::person(index));
    }
    for (index, obj) in db.families.iter().enumerate() {
        by_handle.insert(obj.handle.clone(), ObjectRef::family(index));
    }
    for (index, obj) in db.events.iter().enumerate() {
        by_handle.insert(obj.handle.clone(), ObjectRef::event(index));
    }
    for (index, obj) in db.places.iter().enumerate() {
        by_handle.insert(obj.handle.clone(), ObjectRef::place(index));
    }
    for (index, obj) in db.sources.iter().enumerate() {
        by_handle.insert(obj.handle.clone(), ObjectRef::source(index));
    }
    for (index, obj) in db.media_objects.iter().enumerate() {
        by_handle.insert(obj.handle.clone(), ObjectRef::media(index));
    }
    for (index, obj) in db.repositories.iter().enumerate() {
        by_handle.insert(obj.handle.clone(), ObjectRef::repository(index));
    }
    for (index, obj) in db.notes.iter().enumerate() {
        by_handle.insert(obj.handle.clone(), ObjectRef::note(index));
    }

    let mut forward: HashMap<ObjectRef, Vec<(ObjectRef, String)>> = HashMap::new();
    let mut warnings: Vec<IndexWarning> = Vec::new();

    for (index, obj) in db.people.iter().enumerate() {
        let source = ObjectRef::person(index);
        for ev in &obj.event_refs {
            resolve(
                &by_handle,
                &mut forward,
                &mut warnings,
                source,
                &ev.handle,
                "event",
            );
        }
        for handle in &obj.child_of {
            resolve(
                &by_handle,
                &mut forward,
                &mut warnings,
                source,
                handle,
                "child_of",
            );
        }
        for handle in &obj.parent_in {
            resolve(
                &by_handle,
                &mut forward,
                &mut warnings,
                source,
                handle,
                "parent_in",
            );
        }
        for handle in &obj.note_refs {
            resolve(
                &by_handle,
                &mut forward,
                &mut warnings,
                source,
                handle,
                "note",
            );
        }
        for handle in &obj.media_refs {
            resolve(
                &by_handle,
                &mut forward,
                &mut warnings,
                source,
                handle,
                "media",
            );
        }
    }

    for (index, obj) in db.families.iter().enumerate() {
        let source = ObjectRef::family(index);
        if let Some(father) = &obj.father {
            resolve(
                &by_handle,
                &mut forward,
                &mut warnings,
                source,
                father,
                "father",
            );
        }
        if let Some(mother) = &obj.mother {
            resolve(
                &by_handle,
                &mut forward,
                &mut warnings,
                source,
                mother,
                "mother",
            );
        }
        for child in &obj.child_refs {
            resolve(
                &by_handle,
                &mut forward,
                &mut warnings,
                source,
                &child.handle,
                "child",
            );
        }
        for ev in &obj.event_refs {
            resolve(
                &by_handle,
                &mut forward,
                &mut warnings,
                source,
                &ev.handle,
                "event",
            );
        }
        for handle in &obj.note_refs {
            resolve(
                &by_handle,
                &mut forward,
                &mut warnings,
                source,
                handle,
                "note",
            );
        }
        for handle in &obj.media_refs {
            resolve(
                &by_handle,
                &mut forward,
                &mut warnings,
                source,
                handle,
                "media",
            );
        }
    }

    for (index, obj) in db.events.iter().enumerate() {
        let source = ObjectRef::event(index);
        if let Some(place) = &obj.place {
            resolve(
                &by_handle,
                &mut forward,
                &mut warnings,
                source,
                place,
                "place",
            );
        }
        for handle in &obj.note_refs {
            resolve(
                &by_handle,
                &mut forward,
                &mut warnings,
                source,
                handle,
                "note",
            );
        }
        for handle in &obj.media_refs {
            resolve(
                &by_handle,
                &mut forward,
                &mut warnings,
                source,
                handle,
                "media",
            );
        }
    }

    for (index, obj) in db.places.iter().enumerate() {
        let source = ObjectRef::place(index);
        if let Some(parent) = &obj.parent {
            resolve(
                &by_handle,
                &mut forward,
                &mut warnings,
                source,
                parent,
                "parent_place",
            );
        }
        for handle in &obj.note_refs {
            resolve(
                &by_handle,
                &mut forward,
                &mut warnings,
                source,
                handle,
                "note",
            );
        }
        for handle in &obj.media_refs {
            resolve(
                &by_handle,
                &mut forward,
                &mut warnings,
                source,
                handle,
                "media",
            );
        }
    }

    for (index, obj) in db.sources.iter().enumerate() {
        let source = ObjectRef::source(index);
        if let Some(repo) = &obj.repository {
            resolve(
                &by_handle,
                &mut forward,
                &mut warnings,
                source,
                repo,
                "repository",
            );
        }
        for handle in &obj.note_refs {
            resolve(
                &by_handle,
                &mut forward,
                &mut warnings,
                source,
                handle,
                "note",
            );
        }
        for handle in &obj.media_refs {
            resolve(
                &by_handle,
                &mut forward,
                &mut warnings,
                source,
                handle,
                "media",
            );
        }
    }

    for (index, obj) in db.media_objects.iter().enumerate() {
        let source = ObjectRef::media(index);
        for handle in &obj.note_refs {
            resolve(
                &by_handle,
                &mut forward,
                &mut warnings,
                source,
                handle,
                "note",
            );
        }
    }

    for (index, obj) in db.repositories.iter().enumerate() {
        let source = ObjectRef::repository(index);
        for handle in &obj.note_refs {
            resolve(
                &by_handle,
                &mut forward,
                &mut warnings,
                source,
                handle,
                "note",
            );
        }
    }

    // Notes are leaf nodes — no cross-references in Phase 1.

    let mut reverse: HashMap<ObjectRef, Vec<(ObjectRef, String)>> = HashMap::new();
    // Iterate `forward` in deterministic key order: `forward` is a HashMap
    // whose iteration order is randomized per process, and the `reverse`
    // vectors inherit that order here. Sorting the keys keeps generated
    // output byte-identical across runs (idempotency).
    let mut sources: Vec<&ObjectRef> = forward.keys().collect();
    sources.sort_by_key(|r| (r.object_type as u8, r.index));
    for source in sources {
        for (target, label) in &forward[source] {
            reverse
                .entry(*target)
                .or_default()
                .push((*source, label.clone()));
        }
    }

    let idx = ResolvedIndex {
        by_handle,
        forward,
        reverse,
    };
    (idx, warnings)
}

fn resolve(
    by_handle: &HashMap<String, ObjectRef>,
    forward: &mut HashMap<ObjectRef, Vec<(ObjectRef, String)>>,
    warnings: &mut Vec<IndexWarning>,
    source: ObjectRef,
    handle: &str,
    context: &'static str,
) {
    match by_handle.get(handle) {
        Some(target) => {
            forward
                .entry(source)
                .or_default()
                .push((*target, context.to_string()));
        }
        None => warnings.push(IndexWarning {
            source,
            missing_handle: handle.to_string(),
            context: context.to_string(),
        }),
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{
        ChildRef, DateVal, Event, EventRef, Family, Gender, GrampsDatabase, MediaObject, Name,
        Note, Person, Place, Repository, Source,
    };

    /// The database fixture as built directly from the model types — the same
    /// data as `tests/fixtures/minimal.gramps` (13 objects, all 8 types).
    fn minimal_db() -> GrampsDatabase {
        let mut db = GrampsDatabase::new();

        db.people = vec![
            Person {
                handle: "_p001".into(),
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
                        handle: "_e001".into(),
                        role: Some("Primary".into()),
                    },
                    EventRef {
                        handle: "_e002".into(),
                        role: Some("Primary".into()),
                    },
                ],
                child_of: vec!["_f001".into()],
                parent_in: vec![],
                note_refs: vec!["_n001".into()],
                media_refs: vec![],
            },
            Person {
                handle: "_p002".into(),
                gramps_id: "I0001".into(),
                gender: Gender::Female,
                names: vec![],
                event_refs: vec![EventRef {
                    handle: "_e003".into(),
                    role: Some("Family".into()),
                }],
                child_of: vec![],
                parent_in: vec!["_f001".into()],
                note_refs: vec![],
                media_refs: vec![],
            },
            Person {
                handle: "_p003".into(),
                gramps_id: "I0002".into(),
                gender: Gender::Male,
                names: vec![],
                event_refs: vec![],
                child_of: vec![],
                parent_in: vec!["_f001".into()],
                note_refs: vec![],
                media_refs: vec![],
            },
        ];

        db.families = vec![Family {
            handle: "_f001".into(),
            gramps_id: "F0000".into(),
            rel_type: "Married".into(),
            father: Some("_p003".into()),
            mother: Some("_p002".into()),
            child_refs: vec![ChildRef {
                handle: "_p001".into(),
                father_rel: Some("Birth".into()),
                mother_rel: Some("Birth".into()),
            }],
            event_refs: vec![EventRef {
                handle: "_e003".into(),
                role: Some("Family".into()),
            }],
            note_refs: vec!["_n002".into()],
            media_refs: vec![],
        }];

        db.events = vec![
            Event {
                handle: "_e001".into(),
                gramps_id: "E0000".into(),
                event_type: "Birth".into(),
                date: Some(DateVal {
                    raw: "1867-03-15".into(),
                    year: Some(1867),
                }),
                place: Some("_pl001".into()),
                description: Some("Birth of Harry Meowser".into()),
                note_refs: vec!["_n001".into()],
                media_refs: vec![],
            },
            Event {
                handle: "_e002".into(),
                gramps_id: "E0001".into(),
                event_type: "Death".into(),
                date: Some(DateVal {
                    raw: "1934-01-02".into(),
                    year: Some(1934),
                }),
                place: Some("_pl001".into()),
                description: Some("Death of Harry Meowser".into()),
                note_refs: vec![],
                media_refs: vec![],
            },
            Event {
                handle: "_e003".into(),
                gramps_id: "E0002".into(),
                event_type: "Marriage".into(),
                date: Some(DateVal {
                    raw: "1890-06-01".into(),
                    year: Some(1890),
                }),
                place: None,
                description: None,
                note_refs: vec![],
                media_refs: vec![],
            },
        ];

        db.places = vec![Place {
            handle: "_pl001".into(),
            gramps_id: "P0000".into(),
            place_type: Some("City".into()),
            name: "Whiskerton".into(),
            parent: None,
            note_refs: vec!["_n001".into()],
            media_refs: vec![],
        }];

        db.sources = vec![Source {
            handle: "_s001".into(),
            gramps_id: "S0000".into(),
            title: "Meowser Family Bible".into(),
            author: Some("John Meowser".into()),
            publication_info: Some("Published privately, 1920".into()),
            abbreviation: Some("Bible".into()),
            repository: Some("_r001".into()),
            note_refs: vec!["_n001".into()],
            media_refs: vec![],
        }];

        db.media_objects = vec![MediaObject {
            handle: "_m001".into(),
            gramps_id: "M0000".into(),
            path: "photos/harry_meowser.jpg".into(),
            mime: Some("image/jpeg".into()),
            description: Some("Portrait of Harry Meowser".into()),
            note_refs: vec!["_n001".into()],
        }];

        db.repositories = vec![Repository {
            handle: "_r001".into(),
            gramps_id: "R0000".into(),
            name: "Whiskerton Historical Archive".into(),
            repo_type: Some("Archive".into()),
            address: None,
            url: None,
            note_refs: vec!["_n001".into()],
        }];

        db.notes = vec![
            Note {
                handle: "_n001".into(),
                gramps_id: "N0000".into(),
                note_type: "General".into(),
                text: "This is a biographical note about Harry Meowser.".into(),
            },
            Note {
                handle: "_n002".into(),
                gramps_id: "N0001".into(),
                note_type: "General".into(),
                text: "Family history note for the Meowser family.".into(),
            },
        ];

        db
    }

    fn set_of(links: &[(ObjectRef, String)]) -> Vec<(ObjectRef, String)> {
        let mut v = links.to_vec();
        v.sort_by(|a, b| {
            (a.0.object_type as u8, a.0.index, &a.1).cmp(&(b.0.object_type as u8, b.0.index, &b.1))
        });
        v
    }

    #[test]
    fn by_handle_covers_every_object() {
        let db = minimal_db();
        let (idx, warnings) = build_index(&db);
        assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");

        let mut seen = 0usize;
        for (i, p) in db.people.iter().enumerate() {
            assert_eq!(idx.by_handle(&p.handle), Some(ObjectRef::person(i)));
            seen += 1;
        }
        assert_eq!(idx.by_handle("_p002"), Some(ObjectRef::person(1)));
        assert_eq!(idx.by_handle("_p003"), Some(ObjectRef::person(2)));
        assert_eq!(idx.by_handle("_f001"), Some(ObjectRef::family(0)));
        assert_eq!(idx.by_handle("_e001"), Some(ObjectRef::event(0)));
        assert_eq!(idx.by_handle("_e002"), Some(ObjectRef::event(1)));
        assert_eq!(idx.by_handle("_e003"), Some(ObjectRef::event(2)));
        assert_eq!(idx.by_handle("_pl001"), Some(ObjectRef::place(0)));
        assert_eq!(idx.by_handle("_s001"), Some(ObjectRef::source(0)));
        assert_eq!(idx.by_handle("_m001"), Some(ObjectRef::media(0)));
        assert_eq!(idx.by_handle("_r001"), Some(ObjectRef::repository(0)));
        assert_eq!(idx.by_handle("_n001"), Some(ObjectRef::note(0)));
        assert_eq!(idx.by_handle("_n002"), Some(ObjectRef::note(1)));
        assert_eq!(seen, db.people.len());
        assert_eq!(idx.by_handle("_nonexistent"), None);
    }

    #[test]
    fn forward_links_match_fixture() {
        let db = minimal_db();
        let (idx, warnings) = build_index(&db);
        assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");

        // Harry (I0000): two events, one family (child_of), one note.
        let harry = ObjectRef::person(0);
        let expected = vec![
            (ObjectRef::event(0), "event".to_string()),
            (ObjectRef::event(1), "event".to_string()),
            (ObjectRef::family(0), "child_of".to_string()),
            (ObjectRef::note(0), "note".to_string()),
        ];
        assert_eq!(set_of(idx.forward_links(harry)), set_of(&expected));

        // Family (F0000): father, mother, child, marriage event, note.
        let family = ObjectRef::family(0);
        let expected = vec![
            (ObjectRef::person(2), "father".to_string()),
            (ObjectRef::person(1), "mother".to_string()),
            (ObjectRef::person(0), "child".to_string()),
            (ObjectRef::event(2), "event".to_string()),
            (ObjectRef::note(1), "note".to_string()),
        ];
        assert_eq!(set_of(idx.forward_links(family)), set_of(&expected));

        // Birth event: place + note.
        let birth = ObjectRef::event(0);
        let expected = vec![
            (ObjectRef::place(0), "place".to_string()),
            (ObjectRef::note(0), "note".to_string()),
        ];
        assert_eq!(set_of(idx.forward_links(birth)), set_of(&expected));

        // Source: repository + note.
        let source = ObjectRef::source(0);
        let expected = vec![
            (ObjectRef::repository(0), "repository".to_string()),
            (ObjectRef::note(0), "note".to_string()),
        ];
        assert_eq!(set_of(idx.forward_links(source)), set_of(&expected));

        // Note 0 is a leaf — no forward links.
        assert!(idx.forward_links(ObjectRef::note(0)).is_empty());
    }

    #[test]
    fn reverse_links_are_exact_inversion() {
        let db = minimal_db();
        let (idx, _) = build_index(&db);

        // Everyone except the family references note N0000 (the family
        // references N0001 instead).
        let note0 = ObjectRef::note(0);
        let expected_reverse = vec![
            (ObjectRef::person(0), "note".to_string()),
            (ObjectRef::event(0), "note".to_string()),
            (ObjectRef::place(0), "note".to_string()),
            (ObjectRef::source(0), "note".to_string()),
            (ObjectRef::media(0), "note".to_string()),
            (ObjectRef::repository(0), "note".to_string()),
        ];
        assert_eq!(set_of(idx.reverse_links(note0)), set_of(&expected_reverse));

        // The family's note (N0001) is referenced only by the family.
        let note1 = ObjectRef::note(1);
        let expected = vec![(ObjectRef::family(0), "note".to_string())];
        assert_eq!(set_of(idx.reverse_links(note1)), set_of(&expected));

        // Harry is referenced by his family (as child).
        let harry = ObjectRef::person(0);
        let expected = vec![(ObjectRef::family(0), "child".to_string())];
        assert_eq!(set_of(idx.reverse_links(harry)), set_of(&expected));

        // No one references the marriage event's place-less self — E0002 is
        // referenced by Harry (event_ref) and the family (event_ref).
        let marriage = ObjectRef::event(2);
        let expected = vec![
            (ObjectRef::person(1), "event".to_string()),
            (ObjectRef::family(0), "event".to_string()),
        ];
        assert_eq!(set_of(idx.reverse_links(marriage)), set_of(&expected));
    }

    #[test]
    fn dangling_references_produce_warnings() {
        let mut db = minimal_db();
        // Point Harry's only child_of reference at a non-existent family.
        db.people[0].child_of = vec!["_ghost".into()];
        // Give a person a media reference to a non-existent object.
        db.people[1].media_refs = vec!["_missing_media".into()];

        let (idx, warnings) = build_index(&db);

        assert_eq!(warnings.len(), 2);
        assert!(warnings.iter().any(|w| {
            w.source == ObjectRef::person(0)
                && w.missing_handle == "_ghost"
                && w.context == "child_of"
        }));
        assert!(warnings.iter().any(|w| {
            w.source == ObjectRef::person(1)
                && w.missing_handle == "_missing_media"
                && w.context == "media"
        }));

        // Dangling targets are excluded from the maps: Harry's forward links
        // must not include the ghost family.
        assert!(
            !idx.forward_links(ObjectRef::person(0))
                .iter()
                .any(|(t, _)| *t == ObjectRef::family(0))
        );
    }

    proptest::proptest! {
        /// Invariants that must hold for any database built from the model:
        /// - every handle resolves to an ObjectRef of the right type;
        /// - every forward link has a matching reverse link (bidirectionality);
        /// - every ObjectRef in the maps indexes an existing object.
        #[test]
        fn index_invariants_hold_for_any_db(
            people in 0usize..8,
            families in 0usize..4,
            events in 0usize..8,
        ) {
            let db = make_db(people, families, events);
            let (idx, warnings) = build_index(&db);

            // Every object's handle resolves to itself.
            for (i, p) in db.people.iter().enumerate() {
                assert_eq!(idx.by_handle(&p.handle), Some(ObjectRef::person(i)));
            }

            // forward -> reverse inversion.
            for (source, links) in idx_forward_snapshot(&idx) {
                for (target, label) in links {
                    let rev = idx.reverse_links(target);
                    assert!(
                        rev.iter().any(|(s, l)| *s == source && *l == label),
                        "missing reverse link {label} from {source:?} to {target:?}"
                    );
                }
            }

            // All ObjectRefs in the maps are in-bounds.
            for (ref_, _) in all_map_refs(&idx) {
                let in_bounds = match ref_.object_type {
                    crate::model::ObjectType::Person => ref_.index < db.people.len(),
                    crate::model::ObjectType::Family => ref_.index < db.families.len(),
                    crate::model::ObjectType::Event => ref_.index < db.events.len(),
                    crate::model::ObjectType::Place => ref_.index < db.places.len(),
                    crate::model::ObjectType::Source => ref_.index < db.sources.len(),
                    crate::model::ObjectType::Media => ref_.index < db.media_objects.len(),
                    crate::model::ObjectType::Repository => ref_.index < db.repositories.len(),
                    crate::model::ObjectType::Note => ref_.index < db.notes.len(),
                };
                assert!(in_bounds, "out-of-bounds ObjectRef: {ref_:?}");
            }

            // Warnings only mention handles that are not registered.
            for w in &warnings {
                assert!(idx.by_handle(&w.missing_handle).is_none());
            }
        }
    }

    /// Build a database with `people` people, `families` families and
    /// `events` events that cross-reference each other in a deterministic
    /// pattern, plus one of each remaining type.
    fn make_db(people: usize, families: usize, events: usize) -> GrampsDatabase {
        let mut db = GrampsDatabase::new();

        for i in 0..people {
            db.people.push(Person {
                handle: format!("_p{i:03}"),
                gramps_id: format!("I{i:04}"),
                gender: Gender::Unknown,
                names: vec![],
                event_refs: events
                    .checked_sub(1)
                    .map(|n| EventRef {
                        handle: format!("_e{n:03}"),
                        role: None,
                    })
                    .into_iter()
                    .collect(),
                child_of: (i > 0)
                    .then(|| families.checked_sub(1).map(|n| format!("_f{n:03}")))
                    .flatten()
                    .into_iter()
                    .collect(),
                parent_in: vec![],
                note_refs: vec![],
                media_refs: vec![],
            });
        }

        for i in 0..families {
            db.families.push(Family {
                handle: format!("_f{i:03}"),
                gramps_id: format!("F{i:04}"),
                rel_type: "Married".into(),
                father: people.checked_sub(1).map(|n| format!("_p{n:03}")),
                mother: people.checked_sub(2).map(|n| format!("_p{n:03}")),
                child_refs: (people > 0)
                    .then(|| ChildRef {
                        handle: "_p000".into(),
                        father_rel: None,
                        mother_rel: None,
                    })
                    .into_iter()
                    .collect(),
                event_refs: events
                    .checked_sub(1)
                    .map(|n| EventRef {
                        handle: format!("_e{n:03}"),
                        role: None,
                    })
                    .into_iter()
                    .collect(),
                note_refs: vec![],
                media_refs: vec![],
            });
        }

        for i in 0..events {
            db.events.push(Event {
                handle: format!("_e{i:03}"),
                gramps_id: format!("E{i:04}"),
                event_type: "Birth".into(),
                date: None,
                place: None,
                description: None,
                note_refs: vec![],
                media_refs: vec![],
            });
        }

        db.places.push(Place {
            handle: "_pl001".into(),
            gramps_id: "P0000".into(),
            place_type: None,
            name: "Place".into(),
            parent: None,
            note_refs: vec![],
            media_refs: vec![],
        });
        db.sources.push(Source {
            handle: "_s001".into(),
            gramps_id: "S0000".into(),
            title: "Source".into(),
            author: None,
            publication_info: None,
            abbreviation: None,
            repository: None,
            note_refs: vec![],
            media_refs: vec![],
        });
        db.media_objects.push(MediaObject {
            handle: "_m001".into(),
            gramps_id: "M0000".into(),
            path: "x.jpg".into(),
            mime: None,
            description: None,
            note_refs: vec![],
        });
        db.repositories.push(Repository {
            handle: "_r001".into(),
            gramps_id: "R0000".into(),
            name: "Repo".into(),
            repo_type: None,
            address: None,
            url: None,
            note_refs: vec![],
        });
        db.notes.push(Note {
            handle: "_n001".into(),
            gramps_id: "N0000".into(),
            note_type: "General".into(),
            text: "Note".into(),
        });

        db
    }

    /// Snapshot of the forward map for iteration in property tests.
    fn idx_forward_snapshot(idx: &ResolvedIndex) -> Vec<(ObjectRef, Vec<(ObjectRef, String)>)> {
        let mut keys: Vec<ObjectRef> = idx.forward.keys().copied().collect();
        keys.sort_by_key(|k| (k.object_type as u8, k.index));
        keys.into_iter()
            .map(|k| (k, idx.forward[&k].clone()))
            .collect()
    }

    /// All ObjectRefs appearing as keys or values in the maps.
    fn all_map_refs(idx: &ResolvedIndex) -> Vec<(ObjectRef, String)> {
        let mut out: Vec<(ObjectRef, String)> = Vec::new();
        for (k, v) in idx.forward.iter().chain(idx.reverse.iter()) {
            out.push((*k, "key".into()));
            out.extend(v.iter().map(|(r, l)| (*r, l.clone())));
        }
        out
    }
}
