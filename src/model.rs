use std::path::PathBuf;

// ---------------------------------------------------------------------------
// Enums & shared small types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Gender {
    Male,
    Female,
    Unknown,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ObjectType {
    Person,
    Family,
    Event,
    Place,
    Source,
    Media,
    Repository,
    Note,
}

/// A stable, lifetime-free reference to any object in a GrampsDatabase.
/// The `index` field is the position in the type-specific `Vec`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ObjectRef {
    pub object_type: ObjectType,
    pub index: usize,
}

impl ObjectRef {
    /// Construct an `ObjectRef` for a Person at index `i`.
    pub fn person(i: usize) -> Self {
        Self {
            object_type: ObjectType::Person,
            index: i,
        }
    }
    /// Construct an `ObjectRef` for a Family at index `i`.
    pub fn family(i: usize) -> Self {
        Self {
            object_type: ObjectType::Family,
            index: i,
        }
    }
    /// Construct an `ObjectRef` for an Event at index `i`.
    pub fn event(i: usize) -> Self {
        Self {
            object_type: ObjectType::Event,
            index: i,
        }
    }
    /// Construct an `ObjectRef` for a Place at index `i`.
    pub fn place(i: usize) -> Self {
        Self {
            object_type: ObjectType::Place,
            index: i,
        }
    }
    /// Construct an `ObjectRef` for a Source at index `i`.
    pub fn source(i: usize) -> Self {
        Self {
            object_type: ObjectType::Source,
            index: i,
        }
    }
    /// Construct an `ObjectRef` for a MediaObject at index `i`.
    pub fn media(i: usize) -> Self {
        Self {
            object_type: ObjectType::Media,
            index: i,
        }
    }
    /// Construct an `ObjectRef` for a Repository at index `i`.
    pub fn repository(i: usize) -> Self {
        Self {
            object_type: ObjectType::Repository,
            index: i,
        }
    }
    /// Construct an `ObjectRef` for a Note at index `i`.
    pub fn note(i: usize) -> Self {
        Self {
            object_type: ObjectType::Note,
            index: i,
        }
    }
}

#[derive(Debug, Clone)]
pub struct EventRef {
    pub handle: String,
    /// Role this person plays in the event ("Primary", "Family", etc.).
    /// Reserved for Phase 2 display.
    #[allow(dead_code)]
    pub role: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ChildRef {
    pub handle: String,
    /// Relationship of father to this child ("Birth", "Adopted", etc.).
    /// Reserved for Phase 2 display.
    #[allow(dead_code)]
    pub father_rel: Option<String>,
    /// Relationship of mother to this child ("Birth", "Adopted", etc.).
    /// Reserved for Phase 2 display.
    #[allow(dead_code)]
    pub mother_rel: Option<String>,
}

#[derive(Debug, Clone)]
pub struct DateVal {
    pub raw: String,
    pub year: Option<i32>,
}

#[derive(Debug, Clone)]
pub struct Name {
    pub name_type: Option<String>,
    pub first_name: Option<String>,
    pub surname: Option<String>,
    /// Call name (nickname). Reserved for Phase 2 display.
    #[allow(dead_code)]
    pub call_name: Option<String>,
    /// Name suffix ("Jr.", "III", etc.). Reserved for Phase 2 display.
    #[allow(dead_code)]
    pub suffix: Option<String>,
    /// Name title ("Dr.", "Sir", etc.). Reserved for Phase 2 display.
    #[allow(dead_code)]
    pub title: Option<String>,
    pub display_name: String,
}

// ---------------------------------------------------------------------------
// Object structs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct Person {
    pub handle: String,
    pub gramps_id: String,
    pub gender: Gender,
    pub names: Vec<Name>,
    pub event_refs: Vec<EventRef>,
    pub child_of: Vec<String>,
    pub parent_in: Vec<String>,
    pub note_refs: Vec<String>,
    pub media_refs: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Family {
    pub handle: String,
    pub gramps_id: String,
    pub rel_type: String,
    pub father: Option<String>,
    pub mother: Option<String>,
    pub child_refs: Vec<ChildRef>,
    pub event_refs: Vec<EventRef>,
    pub note_refs: Vec<String>,
    pub media_refs: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Event {
    pub handle: String,
    pub gramps_id: String,
    pub event_type: String,
    pub date: Option<DateVal>,
    pub place: Option<String>,
    pub description: Option<String>,
    pub note_refs: Vec<String>,
    pub media_refs: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Place {
    pub handle: String,
    pub gramps_id: String,
    pub place_type: Option<String>,
    pub name: String,
    pub parent: Option<String>,
    pub note_refs: Vec<String>,
    pub media_refs: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Source {
    pub handle: String,
    pub gramps_id: String,
    pub title: String,
    pub author: Option<String>,
    pub publication_info: Option<String>,
    pub abbreviation: Option<String>,
    pub repository: Option<String>,
    pub note_refs: Vec<String>,
    pub media_refs: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct MediaObject {
    pub handle: String,
    pub gramps_id: String,
    pub path: String,
    pub mime: Option<String>,
    pub description: Option<String>,
    pub note_refs: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Repository {
    pub handle: String,
    pub gramps_id: String,
    pub name: String,
    pub repo_type: Option<String>,
    pub address: Option<String>,
    pub url: Option<String>,
    pub note_refs: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Note {
    pub handle: String,
    pub gramps_id: String,
    pub note_type: String,
    pub text: String,
}

// ---------------------------------------------------------------------------
// Top-level database
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct GrampsDatabase {
    pub people: Vec<Person>,
    pub families: Vec<Family>,
    pub events: Vec<Event>,
    pub places: Vec<Place>,
    pub sources: Vec<Source>,
    pub media_objects: Vec<MediaObject>,
    pub repositories: Vec<Repository>,
    pub notes: Vec<Note>,
}

impl GrampsDatabase {
    pub fn new() -> Self {
        Self {
            people: Vec::new(),
            families: Vec::new(),
            events: Vec::new(),
            places: Vec::new(),
            sources: Vec::new(),
            media_objects: Vec::new(),
            repositories: Vec::new(),
            notes: Vec::new(),
        }
    }

    /// Look up the gramps_id for any ObjectRef.
    pub fn gramps_id(&self, r: ObjectRef) -> &str {
        match r.object_type {
            ObjectType::Person => &self.people[r.index].gramps_id,
            ObjectType::Family => &self.families[r.index].gramps_id,
            ObjectType::Event => &self.events[r.index].gramps_id,
            ObjectType::Place => &self.places[r.index].gramps_id,
            ObjectType::Source => &self.sources[r.index].gramps_id,
            ObjectType::Media => &self.media_objects[r.index].gramps_id,
            ObjectType::Repository => &self.repositories[r.index].gramps_id,
            ObjectType::Note => &self.notes[r.index].gramps_id,
        }
    }
}

impl Default for GrampsDatabase {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Parse-time metadata (provenance)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct ObjectCounts {
    pub people: usize,
    pub families: usize,
    pub events: usize,
    pub places: usize,
    pub sources: usize,
    pub media: usize,
    pub repositories: usize,
    pub notes: usize,
}

impl ObjectCounts {
    pub fn total(&self) -> usize {
        self.people
            + self.families
            + self.events
            + self.places
            + self.sources
            + self.media
            + self.repositories
            + self.notes
    }
}

#[derive(Debug, Clone)]
pub struct ParseMetadata {
    pub source_path: PathBuf,
    pub parsed_at: chrono::DateTime<chrono::Utc>,
    pub gramps_xml_version: Option<String>,
    pub counts: ObjectCounts,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn test_gramps_id_returns_correct_id() {
        let db = GrampsDatabase {
            people: vec![Person {
                handle: "h1".into(),
                gramps_id: "I0000".into(),
                gender: Gender::Male,
                names: vec![],
                event_refs: vec![],
                child_of: vec![],
                parent_in: vec![],
                note_refs: vec![],
                media_refs: vec![],
            }],
            families: vec![Family {
                handle: "h2".into(),
                gramps_id: "F0000".into(),
                rel_type: "Married".into(),
                father: None,
                mother: None,
                child_refs: vec![],
                event_refs: vec![],
                note_refs: vec![],
                media_refs: vec![],
            }],
            events: vec![Event {
                handle: "h3".into(),
                gramps_id: "E0000".into(),
                event_type: "Birth".into(),
                date: None,
                place: None,
                description: None,
                note_refs: vec![],
                media_refs: vec![],
            }],
            places: vec![Place {
                handle: "h4".into(),
                gramps_id: "P0000".into(),
                place_type: None,
                name: "Home".into(),
                parent: None,
                note_refs: vec![],
                media_refs: vec![],
            }],
            sources: vec![Source {
                handle: "h5".into(),
                gramps_id: "S0000".into(),
                title: "Census".into(),
                author: None,
                publication_info: None,
                abbreviation: None,
                repository: None,
                note_refs: vec![],
                media_refs: vec![],
            }],
            media_objects: vec![MediaObject {
                handle: "h6".into(),
                gramps_id: "M0000".into(),
                path: "photo.jpg".into(),
                mime: None,
                description: None,
                note_refs: vec![],
            }],
            repositories: vec![Repository {
                handle: "h7".into(),
                gramps_id: "R0000".into(),
                name: "Archive".into(),
                repo_type: None,
                address: None,
                url: None,
                note_refs: vec![],
            }],
            notes: vec![Note {
                handle: "h8".into(),
                gramps_id: "N0000".into(),
                note_type: "General".into(),
                text: "A note".into(),
            }],
        };

        assert_eq!(
            db.gramps_id(ObjectRef {
                object_type: ObjectType::Person,
                index: 0
            }),
            "I0000"
        );
        assert_eq!(
            db.gramps_id(ObjectRef {
                object_type: ObjectType::Family,
                index: 0
            }),
            "F0000"
        );
        assert_eq!(
            db.gramps_id(ObjectRef {
                object_type: ObjectType::Event,
                index: 0
            }),
            "E0000"
        );
        assert_eq!(
            db.gramps_id(ObjectRef {
                object_type: ObjectType::Place,
                index: 0
            }),
            "P0000"
        );
        assert_eq!(
            db.gramps_id(ObjectRef {
                object_type: ObjectType::Source,
                index: 0
            }),
            "S0000"
        );
        assert_eq!(
            db.gramps_id(ObjectRef {
                object_type: ObjectType::Media,
                index: 0
            }),
            "M0000"
        );
        assert_eq!(
            db.gramps_id(ObjectRef {
                object_type: ObjectType::Repository,
                index: 0
            }),
            "R0000"
        );
        assert_eq!(
            db.gramps_id(ObjectRef {
                object_type: ObjectType::Note,
                index: 0
            }),
            "N0000"
        );
    }

    #[test]
    fn test_object_ref_equality_and_hash() {
        let a = ObjectRef {
            object_type: ObjectType::Person,
            index: 1,
        };
        let b = ObjectRef {
            object_type: ObjectType::Person,
            index: 1,
        };
        let c = ObjectRef {
            object_type: ObjectType::Person,
            index: 2,
        };

        assert_eq!(a, b);
        assert_ne!(a, c);

        let mut map = HashMap::new();
        map.insert(a, "value");
        assert_eq!(map.get(&b), Some(&"value"));
        assert_eq!(map.get(&c), None);
    }

    #[test]
    fn test_object_ref_copy() {
        let a = ObjectRef {
            object_type: ObjectType::Family,
            index: 3,
        };
        let b = a; // Copy
        assert_eq!(a, b); // Both usable
    }

    #[test]
    fn test_gramps_database_new_is_empty() {
        let db = GrampsDatabase::new();
        assert!(db.people.is_empty());
        assert!(db.families.is_empty());
        assert!(db.events.is_empty());
        assert!(db.places.is_empty());
        assert!(db.sources.is_empty());
        assert!(db.media_objects.is_empty());
        assert!(db.repositories.is_empty());
        assert!(db.notes.is_empty());
    }

    #[test]
    fn test_object_counts_total() {
        let counts = ObjectCounts {
            people: 10,
            families: 2,
            events: 15,
            places: 5,
            sources: 3,
            media: 8,
            repositories: 1,
            notes: 20,
        };
        assert_eq!(counts.total(), 64);
    }
}
