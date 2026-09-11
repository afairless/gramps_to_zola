//! Page generation for all 8 object types.
//!
//! Each sub-module implements the generator for one object type plus the
//! home page. Every generator writes a section `_index.md` containing a
//! sorted Markdown link list and one `.md` page per item whose TOML
//! frontmatter the shared templates render.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use crate::error::Error;
use crate::index::ResolvedIndex;
use crate::model::{GrampsDatabase, ObjectRef, ObjectType, ParseMetadata};

use self::label::link_label;

pub mod event;
pub mod family;
pub mod home;
pub mod label;
pub mod media;
pub mod name;
pub mod note;
pub mod person;
pub mod place;
pub mod repository;
pub mod search;
pub mod source;
pub mod timeline;

/// The 8 object types in canonical order.
pub const ALL_OBJECT_TYPES: [ObjectType; 8] = [
    ObjectType::Person,
    ObjectType::Family,
    ObjectType::Event,
    ObjectType::Place,
    ObjectType::Source,
    ObjectType::Media,
    ObjectType::Repository,
    ObjectType::Note,
];

/// URL path segment for an object type's section, e.g.
/// `ObjectType::Person` → `"people"`.
pub fn object_type_url_path(object_type: ObjectType) -> &'static str {
    match object_type {
        ObjectType::Person => "people",
        ObjectType::Family => "families",
        ObjectType::Event => "events",
        ObjectType::Place => "places",
        ObjectType::Source => "sources",
        ObjectType::Media => "media",
        ObjectType::Repository => "repositories",
        ObjectType::Note => "notes",
    }
}

/// Shared generation context: the parsed database, the resolved
/// cross-reference index, the output directory, and (when known) the
/// input `.gramps` file — the latter lets the generators consult the
/// media-copy decision so `<img>` tags are only emitted for files that
/// will actually reach `static/media/`.
pub struct Generator<'a> {
    pub db: &'a GrampsDatabase,
    pub idx: &'a ResolvedIndex,
    pub output_dir: &'a Path,
    /// The input `.gramps` file path. `None` only in test constructors
    /// that never exercise media; see [`Generator::with_source_file`].
    pub source_file: Option<&'a Path>,
}

impl<'a> Generator<'a> {
    pub fn new(db: &'a GrampsDatabase, idx: &'a ResolvedIndex, output_dir: &'a Path) -> Self {
        Self {
            db,
            idx,
            output_dir,
            source_file: None,
        }
    }

    /// Attach the input `.gramps` file so generation and media copying
    /// agree on which media files reach `static/media/`.
    pub fn with_source_file(&self, source_file: &'a Path) -> Self {
        Self {
            db: self.db,
            idx: self.idx,
            output_dir: self.output_dir,
            source_file: Some(source_file),
        }
    }

    /// Generate the home page (`content/_index.md`).
    pub fn generate_home(&self, metadata: &ParseMetadata) -> Result<(), Error> {
        home::generate(self, metadata)
    }

    /// Generate the people section index and item pages.
    pub fn generate_people(&self) -> Result<(), Error> {
        person::generate(self)
    }

    /// Generate the families section index and item pages.
    pub fn generate_families(&self) -> Result<(), Error> {
        family::generate(self)
    }

    /// Generate the events section index and item pages.
    pub fn generate_events(&self) -> Result<(), Error> {
        event::generate(self)
    }

    /// Generate the places section index and item pages.
    pub fn generate_places(&self) -> Result<(), Error> {
        place::generate(self)
    }

    /// Generate the sources section index and item pages.
    pub fn generate_sources(&self) -> Result<(), Error> {
        source::generate(self)
    }

    /// Generate the media section index and item pages.
    pub fn generate_media(&self) -> Result<(), Error> {
        media::generate(self)
    }

    /// Generate the repositories section index and item pages.
    pub fn generate_repositories(&self) -> Result<(), Error> {
        repository::generate(self)
    }

    /// Generate the notes section index and item pages.
    pub fn generate_notes(&self) -> Result<(), Error> {
        note::generate(self)
    }

    /// Generate the site-wide timeline page (`content/timeline/_index.md`).
    pub fn generate_timeline(&self) -> Result<(), Error> {
        timeline::generate(self)
    }

    /// Generate the search page (`content/search.md`).
    pub fn generate_search(&self) -> Result<(), Error> {
        search::generate(self)
    }

    /// Write a Markdown page with TOML frontmatter at `path`.
    ///
    /// `extra` becomes the `[extra]` table; all custom fields live there so
    /// Zola's reserved top-level frontmatter keys are never shadowed.
    pub fn write_page(
        &self,
        path: &Path,
        title: &str,
        template_name: &str,
        extra: Option<toml::Value>,
        body: &str,
    ) -> Result<(), Error> {
        self.write_page_with_frontmatter(path, title, template_name, extra, &[], body)
    }

    /// Write a Markdown page with TOML frontmatter at `path`, allowing
    /// additional top-level frontmatter keys beyond `title`/`template`/
    /// `extra` — e.g. `searchable = false` for the search page, which must
    /// never match itself in its own results.
    pub fn write_page_with_frontmatter(
        &self,
        path: &Path,
        title: &str,
        template_name: &str,
        extra: Option<toml::Value>,
        extra_keys: &[(&str, toml::Value)],
        body: &str,
    ) -> Result<(), Error> {
        let mut front = toml::map::Map::new();
        front.insert("title".into(), toml::Value::String(title.to_string()));
        front.insert(
            "template".into(),
            toml::Value::String(template_name.to_string()),
        );
        for (key, value) in extra_keys {
            front.insert(key.to_string(), value.clone());
        }
        if let Some(extra) = extra {
            front.insert("extra".into(), extra);
        }
        let toml_str = toml::to_string(&toml::Value::Table(front))
            .map_err(|e| Error::Other(format!("frontmatter serialization failed: {e}")))?;
        let content = format!("+++\n{}\n+++\n{}", toml_str.trim_end(), body);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, &content)?;
        Ok(())
    }

    /// Lowercase Gramps ID for use in URL paths and file names.
    pub fn slug(&self, gramps_id: &str) -> String {
        gramps_id.to_lowercase()
    }
}

/// Serialize `[extra.properties]` from display key/value pairs.
pub fn properties_table(props: &[(&str, &str)]) -> toml::Value {
    let mut table = toml::map::Map::new();
    for (key, value) in props {
        table.insert(key.to_string(), toml::Value::String(value.to_string()));
    }
    toml::Value::Table(table)
}

/// Serialize `[extra.links]` or `[extra.referenced_by]` from
/// `(target_ref, label)` pairs, grouped by object type into arrays of
/// `{ id, label, url }` objects. Categories without links are omitted.
pub fn links_table(
    db: &GrampsDatabase,
    idx: &ResolvedIndex,
    links: &[(ObjectRef, String)],
) -> toml::Value {
    let mut by_type: HashMap<ObjectType, Vec<toml::Value>> = HashMap::new();
    for (obj_ref, _) in links {
        let gramps_id = db.gramps_id(*obj_ref);
        let id_str = gramps_id.to_owned();
        let mut entry = toml::map::Map::new();
        entry.insert("id".into(), toml::Value::String(id_str.clone()));
        entry.insert(
            "label".into(),
            toml::Value::String(link_label(db, idx, *obj_ref)),
        );
        entry.insert(
            "url".into(),
            toml::Value::String(format!(
                "/{}/{}/",
                object_type_url_path(obj_ref.object_type),
                id_str.to_lowercase()
            )),
        );
        by_type
            .entry(obj_ref.object_type)
            .or_default()
            .push(toml::Value::Table(entry));
    }

    let mut table = toml::map::Map::new();
    for object_type in ALL_OBJECT_TYPES {
        if let Some(entries) = by_type.remove(&object_type) {
            table.insert(
                object_type_url_path(object_type).to_string(),
                toml::Value::Array(entries),
            );
        }
    }
    toml::Value::Table(table)
}

/// Parse the TOML frontmatter out of a generated `.md` file.
#[cfg(test)]
pub fn parse_frontmatter(path: &Path) -> Result<toml::Value, Error> {
    let raw = fs::read_to_string(path)?;
    let toml_str = raw
        .strip_prefix("+++\n")
        .and_then(|rest| rest.split_once("\n+++"))
        .map(|(front, _)| front)
        .ok_or_else(|| Error::Other(format!("no frontmatter in {}", path.display())))?;
    toml::from_str(toml_str).map_err(|e| {
        Error::Other(format!(
            "invalid frontmatter TOML in {}: {e}",
            path.display()
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ChildRef, Event, EventRef, Family, Gender, Name, Note, Person};

    #[test]
    fn object_type_url_path_maps_each_type() {
        assert_eq!(object_type_url_path(ObjectType::Person), "people");
        assert_eq!(object_type_url_path(ObjectType::Family), "families");
        assert_eq!(object_type_url_path(ObjectType::Event), "events");
        assert_eq!(object_type_url_path(ObjectType::Place), "places");
        assert_eq!(object_type_url_path(ObjectType::Source), "sources");
        assert_eq!(object_type_url_path(ObjectType::Media), "media");
        assert_eq!(object_type_url_path(ObjectType::Repository), "repositories");
        assert_eq!(object_type_url_path(ObjectType::Note), "notes");
    }

    #[test]
    fn properties_table_serializes_pairs() {
        let value = properties_table(&[("Gender", "Male"), ("Birth", "1867-03-15")]);
        let table = value.as_table().unwrap();
        assert_eq!(table["Gender"].as_str(), Some("Male"));
        assert_eq!(table["Birth"].as_str(), Some("1867-03-15"));
    }

    #[test]
    fn slug_lowercases_gramps_ids() {
        let db = GrampsDatabase::new();
        let idx = crate::index::build_index(&db).0;
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());
        assert_eq!(g.slug("I0000"), "i0000");
        assert_eq!(g.slug("Mk12"), "mk12");
    }

    /// Named-person helper: Harry Meowser (I0000).
    fn person(handle: &str, gramps_id: &str, first: &str, surname: &str) -> Person {
        Person {
            handle: handle.into(),
            gramps_id: gramps_id.into(),
            gender: Gender::Male,
            names: vec![Name {
                name_type: None,
                first_name: Some(first.into()),
                surname: Some(surname.into()),
                call_name: None,
                suffix: None,
                title: None,
                display_name: format!("{first} {surname}"),
            }],
            event_refs: vec![],
            child_of: vec![],
            parent_in: vec![],
            note_refs: vec![],
            media_refs: vec![],
        }
    }

    #[test]
    fn links_table_labels_use_object_descriptions() {
        let mut db = GrampsDatabase::new();
        // Harry (I0000) is a child of F0000 (parents Harry & Jane), references
        // note N0000, is the Primary participant of birth event E0000, and
        // F0000 has an unnamed child (I0002) whose label must dedupe.
        let mut harry = person("p_h", "I0000", "Harry", "Meowser");
        harry.event_refs = vec![EventRef {
            handle: "e0".into(),
            role: Some("Primary".into()),
        }];
        harry.child_of = vec!["f0".into()];
        harry.note_refs = vec!["n0".into()];
        db.people.push(harry);
        db.people.push(person("p_j", "I0001", "Jane", "Meowser"));
        db.people.push(Person {
            handle: "p_u".into(),
            gramps_id: "I0002".into(),
            gender: Gender::Unknown,
            names: vec![],
            event_refs: vec![],
            child_of: vec![],
            parent_in: vec![],
            note_refs: vec![],
            media_refs: vec![],
        });
        db.families.push(Family {
            handle: "f0".into(),
            gramps_id: "F0000".into(),
            rel_type: "Married".into(),
            father: Some("p_h".into()),
            mother: Some("p_j".into()),
            child_refs: vec![ChildRef {
                handle: "p_u".into(),
                father_rel: None,
                mother_rel: None,
            }],
            event_refs: vec![],
            note_refs: vec![],
            media_refs: vec![],
        });
        db.events.push(Event {
            handle: "e0".into(),
            gramps_id: "E0000".into(),
            event_type: "Birth".into(),
            date: None,
            place: None,
            description: None,
            note_refs: vec![],
            media_refs: vec![],
        });
        db.notes.push(Note {
            handle: "n0".into(),
            gramps_id: "N0000".into(),
            note_type: "General".into(),
            text: "A short biographical test note.".into(),
        });

        let (idx, _) = crate::index::build_index(&db);

        // Harry's forward links: family (both parents), birth event, note.
        let links = idx.forward_links(ObjectRef::person(0));
        let table = links_table(&db, &idx, links);
        let families = table["families"].as_array().unwrap();
        assert_eq!(
            families[0]["label"].as_str(),
            Some("Harry Meowser & Jane Meowser (F0000)")
        );
        let events = table["events"].as_array().unwrap();
        assert_eq!(
            events[0]["label"].as_str(),
            Some("Birth of Harry Meowser (E0000)")
        );
        let notes = table["notes"].as_array().unwrap();
        assert_eq!(
            notes[0]["label"].as_str(),
            Some("A short biographical test note. (N0000)")
        );

        // The family's forward links include the unnamed child: the label
        // dedupes to the bare ID, never `I0002 (I0002)`.
        let flinks = idx.forward_links(ObjectRef::family(0));
        let ftable = links_table(&db, &idx, flinks);
        let people = ftable["people"].as_array().unwrap();
        let unnamed = people
            .iter()
            .find(|p| p["id"].as_str() == Some("I0002"))
            .unwrap();
        assert_eq!(unnamed["label"].as_str(), Some("I0002"));

        // Reverse links: the note is referenced by Harry under his name.
        let rlinks = idx.reverse_links(ObjectRef::note(0));
        let rtable = links_table(&db, &idx, rlinks);
        let people = rtable["people"].as_array().unwrap();
        assert_eq!(people[0]["label"].as_str(), Some("Harry Meowser (I0000)"));
    }
}
