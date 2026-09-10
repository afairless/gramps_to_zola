use std::fs;
use std::path::Path;

use quick_xml::Reader;
use quick_xml::events::Event as XmlEvent;

use chrono::Datelike;

use crate::error::Error;
use crate::model::{
    ChildRef, DateVal, Event, EventRef, Family, Gender, GrampsDatabase, MediaObject, Name, Note,
    ObjectCounts, ParseMetadata, Person, Place, Repository, Source,
};

/// Parse a Gramps XML file at the given path, returning the database and
/// parse metadata. This is the **ingestion** stage — it validates the XML
/// structure and required fields without transforming data.
pub fn parse_file(path: &Path) -> Result<(GrampsDatabase, ParseMetadata), Error> {
    let source_path = path.to_path_buf();

    let xml_content = fs::read_to_string(path)?;

    let mut reader = Reader::from_str(&xml_content);
    reader.config_mut().trim_text(true);
    reader.config_mut().expand_empty_elements = true;

    let mut db = GrampsDatabase::new();
    let mut buf = Vec::new();
    let mut st = ParseState::new();

    // Nesting depth — used to detect documents that end with unclosed elements
    // (quick-xml returns Eof without an error for truncated input).
    let mut depth: u32 = 0;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(XmlEvent::Start(ref e)) => {
                depth += 1;
                let tag_name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                handle_start(&tag_name, e, &mut st);
            }
            Ok(XmlEvent::Empty(ref e)) => {
                let tag_name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                handle_empty(&tag_name, e, &mut st);
            }
            Ok(XmlEvent::Text(ref e)) => {
                let text = e.unescape().unwrap_or_default().to_string();
                let trimmed = text.trim().to_string();
                if trimmed.is_empty() {
                    continue;
                }
                handle_text(trimmed, &mut st);
            }
            Ok(XmlEvent::End(ref e)) => {
                depth = depth.saturating_sub(1);
                let tag_name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                handle_end(&tag_name, &mut db, &mut st);
            }
            Ok(XmlEvent::Eof) => {
                if depth > 0 {
                    return Err(Error::XmlParse {
                        location: format!("byte offset {}", reader.buffer_position()),
                        message: format!(
                            "unexpected end of file: {depth} element(s) left unclosed"
                        ),
                    });
                }
                break;
            }
            Err(e) => {
                let pos = reader.buffer_position();
                return Err(Error::XmlParse {
                    location: format!("byte offset {}", pos),
                    message: e.to_string(),
                });
            }
            _ => {}
        }
        buf.clear();
    }

    let metadata = ParseMetadata {
        source_path,
        parsed_at: chrono::Utc::now(),
        gramps_xml_version: st.gramps_xml_version.take(),
        counts: ObjectCounts {
            people: db.people.len(),
            families: db.families.len(),
            events: db.events.len(),
            places: db.places.len(),
            sources: db.sources.len(),
            media: db.media_objects.len(),
            repositories: db.repositories.len(),
            notes: db.notes.len(),
        },
    };

    Ok((db, metadata))
}

// ---------------------------------------------------------------------------
// Shared mutable parse state
// ---------------------------------------------------------------------------

struct ParseState {
    gramps_xml_version: Option<String>,

    // Current object being built
    current_person: Option<PersonBuilder>,
    current_family: Option<FamilyBuilder>,
    current_event: Option<EventBuilder>,
    current_place: Option<PlaceBuilder>,
    current_source: Option<SourceBuilder>,
    current_media: Option<MediaBuilder>,
    current_repo: Option<RepositoryBuilder>,
    current_note: Option<NoteBuilder>,

    // Sub-element state
    in_name: bool,
    name_builder: Option<NameBuilder>,
    in_dateval: bool,
    date_raw: Option<String>,
    syear_raw: Option<String>,
    in_pname: bool,
    place_name: Option<String>,

    // Track which text node we're currently inside
    text_target: Option<TextTarget>,
}

impl ParseState {
    fn new() -> Self {
        Self {
            gramps_xml_version: None,
            current_person: None,
            current_family: None,
            current_event: None,
            current_place: None,
            current_source: None,
            current_media: None,
            current_repo: None,
            current_note: None,
            in_name: false,
            name_builder: None,
            in_dateval: false,
            date_raw: None,
            syear_raw: None,
            in_pname: false,
            place_name: None,
            text_target: None,
        }
    }
}

// ---------------------------------------------------------------------------
// Event handlers
// ---------------------------------------------------------------------------

fn handle_start(tag_name: &str, e: &quick_xml::events::BytesStart, st: &mut ParseState) {
    match tag_name {
        "database" => {
            st.gramps_xml_version = get_attr(e, b"xmlns");
        }
        "person" => {
            st.current_person = Some(PersonBuilder::from_start(e));
        }
        "family" => {
            st.current_family = Some(FamilyBuilder::from_start(e));
        }
        "event" => {
            st.current_event = Some(EventBuilder::from_start(e));
        }
        "placeobj" => {
            st.current_place = Some(PlaceBuilder::from_start(e));
        }
        "source" => {
            st.current_source = Some(SourceBuilder::from_start(e));
        }
        "object" => {
            st.current_media = Some(MediaBuilder::from_start(e));
        }
        "repository" => {
            st.current_repo = Some(RepositoryBuilder::from_start(e));
        }
        "note" => {
            st.current_note = Some(NoteBuilder::from_start(e));
        }

        // Person name
        "name" if st.current_person.is_some() => {
            st.in_name = true;
            st.name_builder = Some(NameBuilder::from_start(e));
        }

        // Date
        "dateval" if st.current_event.is_some() => {
            st.in_dateval = true;
            st.date_raw = get_attr(e, b"val");
        }

        // Place name
        "pname" if st.current_place.is_some() => {
            st.in_pname = true;
            st.place_name = get_attr(e, b"value");
        }

        // --- Empty/self-closing elements (emitted as Start+End pairs because
        // expand_empty_elements(true) is configured) ---
        "eventref" => {
            let handle = get_attr(e, b"hlink");
            if let Some(h) = handle {
                let role = get_attr(e, b"role");
                let ev_ref = EventRef { handle: h, role };
                if let Some(ref mut p) = st.current_person {
                    p.event_refs.push(ev_ref);
                } else if let Some(ref mut f) = st.current_family {
                    f.event_refs.push(ev_ref);
                }
            }
        }
        "childof" => {
            if let Some(handle) = get_attr(e, b"hlink")
                && let Some(ref mut p) = st.current_person
            {
                p.child_of.push(handle);
            }
        }
        "parentin" => {
            if let Some(handle) = get_attr(e, b"hlink")
                && let Some(ref mut p) = st.current_person
            {
                p.parent_in.push(handle);
            }
        }
        "childref" => {
            if let Some(handle) = get_attr(e, b"hlink") {
                let father_rel = get_attr(e, b"fatherrel");
                let mother_rel = get_attr(e, b"motherrel");
                let child_ref = ChildRef {
                    handle,
                    father_rel,
                    mother_rel,
                };
                if let Some(ref mut f) = st.current_family {
                    f.child_refs.push(child_ref);
                }
            }
        }
        "father" => {
            if let Some(handle) = get_attr(e, b"hlink")
                && let Some(ref mut f) = st.current_family
            {
                f.father = Some(handle);
            }
        }
        "mother" => {
            if let Some(handle) = get_attr(e, b"hlink")
                && let Some(ref mut f) = st.current_family
            {
                f.mother = Some(handle);
            }
        }
        "rel" => {
            if let Some(ref mut family) = st.current_family
                && let Some(rel_type) = get_attr(e, b"type")
            {
                family.rel_type = rel_type;
            }
        }
        "noteref" => {
            if let Some(handle) = get_attr(e, b"hlink") {
                if let Some(ref mut p) = st.current_person {
                    p.note_refs.push(handle);
                } else if let Some(ref mut f) = st.current_family {
                    f.note_refs.push(handle);
                } else if let Some(ref mut ev) = st.current_event {
                    ev.note_refs.push(handle);
                } else if let Some(ref mut pl) = st.current_place {
                    pl.note_refs.push(handle);
                } else if let Some(ref mut s) = st.current_source {
                    s.note_refs.push(handle);
                } else if let Some(ref mut m) = st.current_media {
                    m.note_refs.push(handle);
                } else if let Some(ref mut r) = st.current_repo {
                    r.note_refs.push(handle);
                }
            }
        }
        "objref" => {
            if let Some(handle) = get_attr(e, b"hlink") {
                if let Some(ref mut p) = st.current_person {
                    p.media_refs.push(handle);
                } else if let Some(ref mut f) = st.current_family {
                    f.media_refs.push(handle);
                }
            }
        }
        "placeref" => {
            if let Some(handle) = get_attr(e, b"hlink")
                && let Some(ref mut pl) = st.current_place
            {
                pl.parent = Some(handle);
            }
        }
        "place" => {
            if let Some(handle) = get_attr(e, b"hlink")
                && let Some(ref mut ev) = st.current_event
            {
                ev.place = Some(handle);
            }
        }
        "reporef" => {
            if let Some(handle) = get_attr(e, b"hlink")
                && let Some(ref mut s) = st.current_source
            {
                s.repository = Some(handle);
            }
        }
        "file" => {
            if let Some(ref mut m) = st.current_media {
                if let Some(path) = get_attr(e, b"src") {
                    m.path = path;
                }
                m.mime = get_attr(e, b"mime");
                m.description = get_attr(e, b"description");
            }
        }

        // Known structural/decorative elements with no data we extract.
        // Explicit no-ops so they are not logged as unknown.
        "header" | "researcher" | "created" | "styling" | "dateyear" | "datemonth" | "dateday" => {}

        // Top-level container elements and the researcher's own <name>
        // (guarded `"name"` arm above already handled person names):
        // structural wrappers with no data to extract.
        "people" | "families" | "events" | "places" | "sources" | "objects" | "repositories"
        | "notes" | "name" => {}

        // Text content elements
        "gender" => st.text_target = Some(TextTarget::Gender),
        "type" => st.text_target = Some(TextTarget::Type),
        "first" => st.text_target = Some(TextTarget::FirstName),
        "surname" => st.text_target = Some(TextTarget::Surname),
        "call" => st.text_target = Some(TextTarget::CallName),
        "suffix" => st.text_target = Some(TextTarget::Suffix),
        "title" if st.in_name => st.text_target = Some(TextTarget::Title),
        "value" if st.in_pname => st.text_target = Some(TextTarget::PlaceValue),
        "ptype" => st.text_target = Some(TextTarget::PlaceType),
        "stitle" => st.text_target = Some(TextTarget::SourceTitle),
        "sauthor" => st.text_target = Some(TextTarget::SourceAuthor),
        "spubinfo" => st.text_target = Some(TextTarget::SourcePubInfo),
        "sabbrev" => st.text_target = Some(TextTarget::SourceAbbrev),
        "rname" => st.text_target = Some(TextTarget::RepoName),
        "rtype" => st.text_target = Some(TextTarget::RepoType),
        "description" => st.text_target = Some(TextTarget::Description),
        "notetype" => st.text_target = Some(TextTarget::NoteType),
        "syear" => st.text_target = Some(TextTarget::SYear),
        "text" if st.current_note.is_some() => st.text_target = Some(TextTarget::NoteText),
        "address" => st.text_target = Some(TextTarget::Address),
        "url" => st.text_target = Some(TextTarget::Url),
        "mediatype" => st.text_target = Some(TextTarget::MediaType),

        _ => {
            log::warn!("Unknown XML element <{}>", tag_name);
        }
    }
}

// Kept as a defensive fallback: with `expand_empty_elements(true)` configured,
// quick-xml never emits `Empty` events (self-closing tags arrive as Start+End
// pairs handled by `handle_start`), but this keeps parsing correct if that
// config ever changes.
fn handle_empty(tag_name: &str, e: &quick_xml::events::BytesStart, st: &mut ParseState) {
    match tag_name {
        "eventref" => {
            let handle = get_attr(e, b"hlink");
            if let Some(h) = handle {
                let role = get_attr(e, b"role");
                let ev_ref = EventRef { handle: h, role };
                if let Some(ref mut p) = st.current_person {
                    p.event_refs.push(ev_ref);
                } else if let Some(ref mut f) = st.current_family {
                    f.event_refs.push(ev_ref);
                }
            }
        }
        "childof" => {
            if let Some(handle) = get_attr(e, b"hlink")
                && let Some(ref mut p) = st.current_person
            {
                p.child_of.push(handle);
            }
        }
        "parentin" => {
            if let Some(handle) = get_attr(e, b"hlink")
                && let Some(ref mut p) = st.current_person
            {
                p.parent_in.push(handle);
            }
        }
        "childref" => {
            if let Some(handle) = get_attr(e, b"hlink") {
                let father_rel = get_attr(e, b"fatherrel");
                let mother_rel = get_attr(e, b"motherrel");
                let child_ref = ChildRef {
                    handle,
                    father_rel,
                    mother_rel,
                };
                if let Some(ref mut f) = st.current_family {
                    f.child_refs.push(child_ref);
                }
            }
        }
        "father" => {
            if let Some(handle) = get_attr(e, b"hlink")
                && let Some(ref mut f) = st.current_family
            {
                f.father = Some(handle);
            }
        }
        "mother" => {
            if let Some(handle) = get_attr(e, b"hlink")
                && let Some(ref mut f) = st.current_family
            {
                f.mother = Some(handle);
            }
        }
        "rel" => {
            if let Some(ref mut family) = st.current_family
                && let Some(rel_type) = get_attr(e, b"type")
            {
                family.rel_type = rel_type;
            }
        }
        "noteref" => {
            if let Some(handle) = get_attr(e, b"hlink") {
                if let Some(ref mut p) = st.current_person {
                    p.note_refs.push(handle);
                } else if let Some(ref mut f) = st.current_family {
                    f.note_refs.push(handle);
                } else if let Some(ref mut ev) = st.current_event {
                    ev.note_refs.push(handle);
                } else if let Some(ref mut pl) = st.current_place {
                    pl.note_refs.push(handle);
                } else if let Some(ref mut s) = st.current_source {
                    s.note_refs.push(handle);
                } else if let Some(ref mut m) = st.current_media {
                    m.note_refs.push(handle);
                } else if let Some(ref mut r) = st.current_repo {
                    r.note_refs.push(handle);
                }
            }
        }
        "objref" => {
            if let Some(handle) = get_attr(e, b"hlink") {
                if let Some(ref mut p) = st.current_person {
                    p.media_refs.push(handle);
                } else if let Some(ref mut f) = st.current_family {
                    f.media_refs.push(handle);
                }
            }
        }
        "placeref" => {
            if let Some(handle) = get_attr(e, b"hlink")
                && let Some(ref mut pl) = st.current_place
            {
                pl.parent = Some(handle);
            }
        }
        "place" => {
            if let Some(handle) = get_attr(e, b"hlink")
                && let Some(ref mut ev) = st.current_event
            {
                ev.place = Some(handle);
            }
        }
        "reporef" => {
            if let Some(handle) = get_attr(e, b"hlink")
                && let Some(ref mut s) = st.current_source
            {
                s.repository = Some(handle);
            }
        }
        "file" => {
            if let Some(ref mut m) = st.current_media {
                if let Some(path) = get_attr(e, b"src") {
                    m.path = path;
                }
                m.mime = get_attr(e, b"mime");
                m.description = get_attr(e, b"description");
            }
        }
        _ => {
            log::warn!("Unknown empty XML element <{}>", tag_name);
        }
    }
}

fn handle_text(trimmed: String, st: &mut ParseState) {
    match st.text_target.take() {
        Some(TextTarget::Gender) => {
            if let Some(ref mut p) = st.current_person {
                p.gender = match trimmed.as_str() {
                    "M" => Gender::Male,
                    "F" => Gender::Female,
                    "U" => Gender::Unknown,
                    _ => Gender::Other,
                };
            }
        }
        Some(TextTarget::Type) => {
            if let Some(ref mut ev) = st.current_event {
                ev.event_type = trimmed;
            }
        }
        Some(TextTarget::FirstName) => {
            if let Some(ref mut nb) = st.name_builder {
                nb.first_name = Some(trimmed);
            }
        }
        Some(TextTarget::Surname) => {
            if let Some(ref mut nb) = st.name_builder {
                nb.surname = Some(trimmed);
            }
        }
        Some(TextTarget::CallName) => {
            if let Some(ref mut nb) = st.name_builder {
                nb.call_name = Some(trimmed);
            }
        }
        Some(TextTarget::Suffix) => {
            if let Some(ref mut nb) = st.name_builder {
                nb.suffix = Some(trimmed);
            }
        }
        Some(TextTarget::Title) => {
            if let Some(ref mut nb) = st.name_builder {
                nb.set_title(trimmed);
            }
        }
        Some(TextTarget::PlaceValue) => {
            if st.in_pname {
                st.place_name = Some(trimmed);
            }
        }
        Some(TextTarget::PlaceType) => {
            if let Some(ref mut pl) = st.current_place
                && pl.place_type.is_none()
            {
                pl.place_type = Some(trimmed);
            }
        }
        Some(TextTarget::SourceTitle) => {
            if let Some(ref mut s) = st.current_source {
                s.title = trimmed;
            }
        }
        Some(TextTarget::SourceAuthor) => {
            if let Some(ref mut s) = st.current_source {
                s.author = Some(trimmed);
            }
        }
        Some(TextTarget::SourcePubInfo) => {
            if let Some(ref mut s) = st.current_source {
                s.publication_info = Some(trimmed);
            }
        }
        Some(TextTarget::SourceAbbrev) => {
            if let Some(ref mut s) = st.current_source {
                s.abbreviation = Some(trimmed);
            }
        }
        Some(TextTarget::RepoName) => {
            if let Some(ref mut r) = st.current_repo {
                r.name = trimmed;
            }
        }
        Some(TextTarget::RepoType) => {
            if let Some(ref mut r) = st.current_repo {
                r.repo_type = Some(trimmed);
            }
        }
        Some(TextTarget::Description) => {
            if let Some(ref mut ev) = st.current_event {
                ev.description = Some(trimmed);
            }
        }
        Some(TextTarget::SYear) => {
            // Only meaningful inside a <dateval>; a stray <syear> elsewhere is
            // ignored (guarded by the existing in_dateval state).
            if st.in_dateval {
                st.syear_raw = Some(trimmed);
            }
        }
        Some(TextTarget::NoteType) => {
            // The `type` attribute (read in NoteBuilder::from_start) wins;
            // <notetype> text only fills when no attribute was present.
            if let Some(ref mut n) = st.current_note
                && n.note_type.is_empty()
            {
                n.note_type = trimmed;
            }
        }
        Some(TextTarget::NoteText) => {
            if let Some(ref mut n) = st.current_note {
                n.text = trimmed;
            }
        }
        Some(TextTarget::Address) => {
            if let Some(ref mut r) = st.current_repo {
                r.address = Some(trimmed);
            }
        }
        Some(TextTarget::Url) => {
            if let Some(ref mut r) = st.current_repo {
                r.url = Some(trimmed);
            }
        }
        Some(TextTarget::MediaType) => {}
        None => {}
    }
}

fn handle_end(tag_name: &str, db: &mut GrampsDatabase, st: &mut ParseState) {
    match tag_name {
        "person" => {
            if let Some(pb) = st.current_person.take() {
                db.people.push(pb.build());
            }
        }
        "family" => {
            if let Some(fb) = st.current_family.take() {
                db.families.push(fb.build());
            }
        }
        "event" => {
            if let Some(eb) = st.current_event.take() {
                db.events.push(eb.build());
            }
        }
        "placeobj" => {
            if let Some(pb) = st.current_place.take() {
                db.places.push(pb.build());
            }
        }
        "source" => {
            if let Some(sb) = st.current_source.take() {
                db.sources.push(sb.build());
            }
        }
        "object" => {
            if let Some(mb) = st.current_media.take() {
                db.media_objects.push(mb.build());
            }
        }
        "repository" => {
            if let Some(rb) = st.current_repo.take() {
                db.repositories.push(rb.build());
            }
        }
        "note" => {
            if let Some(nb) = st.current_note.take() {
                db.notes.push(nb.build());
            }
        }
        "name" if st.in_name => {
            if let Some(nb) = st.name_builder.take()
                && let Some(ref mut p) = st.current_person
            {
                p.names.push(nb.build());
            }
            st.in_name = false;
        }
        "dateval" if st.in_dateval => {
            st.in_dateval = false;
            let raw = st.date_raw.take().unwrap_or_default();
            // The `val` attribute is the primary source; <syear> (inside
            // <dateyear>) is the fallback for files that omit it.
            let year =
                parse_year(&raw).or_else(|| parse_year(st.syear_raw.as_deref().unwrap_or("")));
            st.syear_raw = None;
            if let Some(ref mut eb) = st.current_event {
                eb.date = Some(DateVal { raw, year });
            }
        }
        "pname" if st.in_pname => {
            st.in_pname = false;
            if let Some(ref mut pb) = st.current_place {
                pb.name = st.place_name.take().unwrap_or_default();
            }
        }
        _ => {}
    }

    // Reset text target on any end tag
    st.text_target = None;
}

// ---------------------------------------------------------------------------
// Helper: extract an attribute value from an XML event
// ---------------------------------------------------------------------------

fn get_attr(e: &quick_xml::events::BytesStart, name: &[u8]) -> Option<String> {
    e.attributes()
        .filter_map(|a| a.ok())
        .find(|a| a.key.as_ref() == name)
        .map(|a| String::from_utf8_lossy(&a.value).to_string())
}

// ---------------------------------------------------------------------------
// Date year derivation
// ---------------------------------------------------------------------------

/// Derive a year from a raw date string, or `None` when no year can be found.
///
/// Strategy:
/// 1. Full ISO dates (`%Y-%m-%d`) are validated by chrono and yield their
///    year directly. chrono 0.4 has no lax date parser, so partial dates
///    (`"2000-03"`) and free-text dates (`"about 1800"`) fall through.
/// 2. Otherwise scan for the first run of 4+ ASCII digits and parse it as an
///    `i32` (covers partial and free-text dates).
/// 3. Otherwise `None` (sorts last; the raw string is still displayed).
fn parse_year(s: &str) -> Option<i32> {
    if let Ok(date) = chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        return Some(date.year());
    }
    let mut digits = String::new();
    for c in s.chars() {
        if c.is_ascii_digit() {
            digits.push(c);
        } else if digits.len() >= 4 {
            break;
        } else {
            digits.clear();
        }
    }
    if digits.len() >= 4 {
        digits.parse::<i32>().ok()
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Text target enum
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
enum TextTarget {
    Gender,
    Type,
    FirstName,
    Surname,
    CallName,
    Suffix,
    Title,
    PlaceValue,
    PlaceType,
    SourceTitle,
    SourceAuthor,
    SourcePubInfo,
    SourceAbbrev,
    RepoName,
    RepoType,
    Description,
    NoteType,
    SYear,
    NoteText,
    Address,
    Url,
    MediaType,
}

// ---------------------------------------------------------------------------
// Builder types
// ---------------------------------------------------------------------------

struct PersonBuilder {
    handle: String,
    gramps_id: String,
    gender: Gender,
    names: Vec<Name>,
    event_refs: Vec<EventRef>,
    child_of: Vec<String>,
    parent_in: Vec<String>,
    note_refs: Vec<String>,
    media_refs: Vec<String>,
}

impl PersonBuilder {
    fn from_start(e: &quick_xml::events::BytesStart) -> Self {
        let handle = get_attr(e, b"handle").unwrap_or_default();
        let gramps_id = get_attr(e, b"id").unwrap_or_default();
        if handle.is_empty() {
            log::warn!("Person missing required 'handle' attribute");
        }
        if gramps_id.is_empty() {
            log::warn!("Person missing required 'id' attribute");
        }
        Self {
            handle,
            gramps_id,
            gender: Gender::Unknown,
            names: Vec::new(),
            event_refs: Vec::new(),
            child_of: Vec::new(),
            parent_in: Vec::new(),
            note_refs: Vec::new(),
            media_refs: Vec::new(),
        }
    }

    fn build(self) -> Person {
        Person {
            handle: self.handle,
            gramps_id: self.gramps_id,
            gender: self.gender,
            names: self.names,
            event_refs: self.event_refs,
            child_of: self.child_of,
            parent_in: self.parent_in,
            note_refs: self.note_refs,
            media_refs: self.media_refs,
        }
    }
}

struct FamilyBuilder {
    handle: String,
    gramps_id: String,
    rel_type: String,
    father: Option<String>,
    mother: Option<String>,
    child_refs: Vec<ChildRef>,
    event_refs: Vec<EventRef>,
    note_refs: Vec<String>,
    media_refs: Vec<String>,
}

impl FamilyBuilder {
    fn from_start(e: &quick_xml::events::BytesStart) -> Self {
        let handle = get_attr(e, b"handle").unwrap_or_default();
        let gramps_id = get_attr(e, b"id").unwrap_or_default();
        if handle.is_empty() {
            log::warn!("Family missing required 'handle' attribute");
        }
        if gramps_id.is_empty() {
            log::warn!("Family missing required 'id' attribute");
        }
        Self {
            handle,
            gramps_id,
            rel_type: String::new(),
            father: None,
            mother: None,
            child_refs: Vec::new(),
            event_refs: Vec::new(),
            note_refs: Vec::new(),
            media_refs: Vec::new(),
        }
    }

    fn build(self) -> Family {
        Family {
            handle: self.handle,
            gramps_id: self.gramps_id,
            rel_type: self.rel_type,
            father: self.father,
            mother: self.mother,
            child_refs: self.child_refs,
            event_refs: self.event_refs,
            note_refs: self.note_refs,
            media_refs: self.media_refs,
        }
    }
}

struct EventBuilder {
    handle: String,
    gramps_id: String,
    event_type: String,
    date: Option<DateVal>,
    place: Option<String>,
    description: Option<String>,
    note_refs: Vec<String>,
    media_refs: Vec<String>,
}

impl EventBuilder {
    fn from_start(e: &quick_xml::events::BytesStart) -> Self {
        let handle = get_attr(e, b"handle").unwrap_or_default();
        let gramps_id = get_attr(e, b"id").unwrap_or_default();
        if handle.is_empty() {
            log::warn!("Event missing required 'handle' attribute");
        }
        if gramps_id.is_empty() {
            log::warn!("Event missing required 'id' attribute");
        }
        Self {
            handle,
            gramps_id,
            event_type: String::new(),
            date: None,
            place: None,
            description: None,
            note_refs: Vec::new(),
            media_refs: Vec::new(),
        }
    }

    fn build(self) -> Event {
        Event {
            handle: self.handle,
            gramps_id: self.gramps_id,
            event_type: self.event_type,
            date: self.date,
            place: self.place,
            description: self.description,
            note_refs: self.note_refs,
            media_refs: self.media_refs,
        }
    }
}

struct PlaceBuilder {
    handle: String,
    gramps_id: String,
    place_type: Option<String>,
    name: String,
    parent: Option<String>,
    note_refs: Vec<String>,
    media_refs: Vec<String>,
}

impl PlaceBuilder {
    fn from_start(e: &quick_xml::events::BytesStart) -> Self {
        let handle = get_attr(e, b"handle").unwrap_or_default();
        let gramps_id = get_attr(e, b"id").unwrap_or_default();
        if handle.is_empty() {
            log::warn!("Place missing required 'handle' attribute");
        }
        if gramps_id.is_empty() {
            log::warn!("Place missing required 'id' attribute");
        }
        Self {
            handle,
            gramps_id,
            // Attribute form: <placeobj type="Country"/>. <ptype> text is the
            // fallback for files that lack the attribute.
            place_type: get_attr(e, b"type"),
            name: String::new(),
            parent: None,
            note_refs: Vec::new(),
            media_refs: Vec::new(),
        }
    }

    fn build(self) -> Place {
        Place {
            handle: self.handle,
            gramps_id: self.gramps_id,
            place_type: self.place_type,
            name: self.name,
            parent: self.parent,
            note_refs: self.note_refs,
            media_refs: self.media_refs,
        }
    }
}

struct SourceBuilder {
    handle: String,
    gramps_id: String,
    title: String,
    author: Option<String>,
    publication_info: Option<String>,
    abbreviation: Option<String>,
    repository: Option<String>,
    note_refs: Vec<String>,
    media_refs: Vec<String>,
}

impl SourceBuilder {
    fn from_start(e: &quick_xml::events::BytesStart) -> Self {
        let handle = get_attr(e, b"handle").unwrap_or_default();
        let gramps_id = get_attr(e, b"id").unwrap_or_default();
        if handle.is_empty() {
            log::warn!("Source missing required 'handle' attribute");
        }
        if gramps_id.is_empty() {
            log::warn!("Source missing required 'id' attribute");
        }
        Self {
            handle,
            gramps_id,
            title: String::new(),
            author: None,
            publication_info: None,
            abbreviation: None,
            repository: None,
            note_refs: Vec::new(),
            media_refs: Vec::new(),
        }
    }

    fn build(self) -> Source {
        Source {
            handle: self.handle,
            gramps_id: self.gramps_id,
            title: self.title,
            author: self.author,
            publication_info: self.publication_info,
            abbreviation: self.abbreviation,
            repository: self.repository,
            note_refs: self.note_refs,
            media_refs: self.media_refs,
        }
    }
}

struct MediaBuilder {
    handle: String,
    gramps_id: String,
    path: String,
    mime: Option<String>,
    description: Option<String>,
    note_refs: Vec<String>,
}

impl MediaBuilder {
    fn from_start(e: &quick_xml::events::BytesStart) -> Self {
        let handle = get_attr(e, b"handle").unwrap_or_default();
        let gramps_id = get_attr(e, b"id").unwrap_or_default();
        if handle.is_empty() {
            log::warn!("MediaObject missing required 'handle' attribute");
        }
        if gramps_id.is_empty() {
            log::warn!("MediaObject missing required 'id' attribute");
        }
        Self {
            handle,
            gramps_id,
            path: String::new(),
            mime: None,
            description: None,
            note_refs: Vec::new(),
        }
    }

    fn build(self) -> MediaObject {
        MediaObject {
            handle: self.handle,
            gramps_id: self.gramps_id,
            path: self.path,
            mime: self.mime,
            description: self.description,
            note_refs: self.note_refs,
        }
    }
}

struct RepositoryBuilder {
    handle: String,
    gramps_id: String,
    name: String,
    repo_type: Option<String>,
    address: Option<String>,
    url: Option<String>,
    note_refs: Vec<String>,
}

impl RepositoryBuilder {
    fn from_start(e: &quick_xml::events::BytesStart) -> Self {
        let handle = get_attr(e, b"handle").unwrap_or_default();
        let gramps_id = get_attr(e, b"id").unwrap_or_default();
        if handle.is_empty() {
            log::warn!("Repository missing required 'handle' attribute");
        }
        if gramps_id.is_empty() {
            log::warn!("Repository missing required 'id' attribute");
        }
        Self {
            handle,
            gramps_id,
            name: String::new(),
            repo_type: None,
            address: None,
            url: None,
            note_refs: Vec::new(),
        }
    }

    fn build(self) -> Repository {
        Repository {
            handle: self.handle,
            gramps_id: self.gramps_id,
            name: self.name,
            repo_type: self.repo_type,
            address: self.address,
            url: self.url,
            note_refs: self.note_refs,
        }
    }
}

struct NoteBuilder {
    handle: String,
    gramps_id: String,
    note_type: String,
    text: String,
}

impl NoteBuilder {
    fn from_start(e: &quick_xml::events::BytesStart) -> Self {
        let handle = get_attr(e, b"handle").unwrap_or_default();
        let gramps_id = get_attr(e, b"id").unwrap_or_default();
        if handle.is_empty() {
            log::warn!("Note missing required 'handle' attribute");
        }
        if gramps_id.is_empty() {
            log::warn!("Note missing required 'id' attribute");
        }
        Self {
            handle,
            gramps_id,
            // Attribute form: <note type="Person Note"/>. <notetype> text is
            // the fallback for files that lack the attribute.
            note_type: get_attr(e, b"type").unwrap_or_default(),
            text: String::new(),
        }
    }

    fn build(self) -> Note {
        Note {
            handle: self.handle,
            gramps_id: self.gramps_id,
            note_type: self.note_type,
            text: self.text,
        }
    }
}

struct NameBuilder {
    name_type: Option<String>,
    first_name: Option<String>,
    surname: Option<String>,
    call_name: Option<String>,
    suffix: Option<String>,
    title: Option<String>,
    display_name: String,
}

impl NameBuilder {
    fn from_start(e: &quick_xml::events::BytesStart) -> Self {
        let display_name = get_attr(e, b"display")
            .or_else(|| get_attr(e, b"sort"))
            .unwrap_or_default();
        Self {
            name_type: get_attr(e, b"type"),
            first_name: None,
            surname: None,
            call_name: None,
            suffix: None,
            title: None,
            display_name,
        }
    }

    fn set_title(&mut self, val: String) {
        self.title = Some(val);
    }

    fn build(self) -> Name {
        // Real Gramps exports often omit the display/sort attributes; fall
        // back to a joined "First Surname" so no name renders blank.
        let display_name = if self.display_name.is_empty() {
            [self.first_name.as_deref(), self.surname.as_deref()]
                .into_iter()
                .flatten()
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
        } else {
            self.display_name
        };
        Name {
            name_type: self.name_type,
            first_name: self.first_name,
            surname: self.surname,
            call_name: self.call_name,
            suffix: self.suffix,
            title: self.title,
            display_name,
        }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn fixture_path(name: &str) -> PathBuf {
        let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        p.push("tests");
        p.push("fixtures");
        p.push(name);
        p
    }

    #[test]
    fn test_parse_minimal_success() {
        let result = parse_file(&fixture_path("minimal.gramps"));
        let (db, meta) = result.unwrap();

        // Check at least basic parsing works
        assert!(
            db.people.len() == 3,
            "expected 3 people, got {}",
            db.people.len()
        );
        assert!(db.families.len() == 1, "expected 1 family");
        assert!(db.events.len() == 3, "expected 3 events");
        assert!(db.places.len() == 1, "expected 1 place");
        assert!(db.sources.len() == 1, "expected 1 source");
        assert!(db.media_objects.len() == 1, "expected 1 media");
        assert!(db.repositories.len() == 1, "expected 1 repo");
        assert!(
            db.notes.len() == 2,
            "expected 2 notes, got {}",
            db.notes.len()
        );

        assert_eq!(meta.counts.people, 3);
        assert_eq!(meta.counts.total(), 13);

        // Check a person
        let harry = &db.people[0];
        assert_eq!(harry.handle, "_p001");
        assert_eq!(harry.gramps_id, "I0000");
        assert_eq!(harry.gender, Gender::Male);
        assert_eq!(harry.names.len(), 1);
        assert_eq!(harry.names[0].display_name, "Harry Meowser");
        assert_eq!(harry.names[0].first_name.as_deref(), Some("Harry"));
        assert_eq!(harry.names[0].surname.as_deref(), Some("Meowser"));

        // Event refs
        assert_eq!(harry.event_refs.len(), 2);
        assert_eq!(harry.event_refs[0].handle, "_e001");
        assert_eq!(harry.event_refs[0].role.as_deref(), Some("Primary"));

        // Family cross-refs
        assert_eq!(harry.child_of.len(), 1);
        assert_eq!(harry.child_of[0], "_f001");

        // Notes
        assert_eq!(harry.note_refs.len(), 1);
        assert_eq!(harry.note_refs[0], "_n001");

        // Check family
        let fam = &db.families[0];
        assert_eq!(fam.handle, "_f001");
        assert_eq!(fam.gramps_id, "F0000");
        assert_eq!(fam.rel_type, "Married");
        assert_eq!(fam.father.as_deref(), Some("_p003"));
        assert_eq!(fam.mother.as_deref(), Some("_p002"));
        assert_eq!(fam.child_refs.len(), 1);
        assert_eq!(fam.child_refs[0].handle, "_p001");
        assert_eq!(fam.child_refs[0].father_rel.as_deref(), Some("Birth"));

        // Check event
        let ev = &db.events[0];
        assert_eq!(ev.handle, "_e001");
        assert_eq!(ev.gramps_id, "E0000");
        assert_eq!(ev.event_type, "Birth");
        assert!(ev.date.is_some());
        assert_eq!(ev.date.as_ref().unwrap().raw, "1867-03-15");
        // The fixture encodes the year twice (val attr + <syear> child); both
        // must yield the same derived year.
        assert_eq!(ev.date.as_ref().unwrap().year, Some(1867));
        assert_eq!(ev.place.as_deref(), Some("_pl001"));
        assert_eq!(ev.description.as_deref(), Some("Birth of Harry Meowser"));

        // Check place
        let pl = &db.places[0];
        assert_eq!(pl.handle, "_pl001");
        assert_eq!(pl.gramps_id, "P0000");
        assert_eq!(pl.place_type.as_deref(), Some("City"));
        assert_eq!(pl.name, "Whiskerton");

        // Check source
        let src = &db.sources[0];
        assert_eq!(src.handle, "_s001");
        assert_eq!(src.title, "Meowser Family Bible");
        assert_eq!(src.author.as_deref(), Some("John Meowser"));
        assert_eq!(src.repository.as_deref(), Some("_r001"));

        // Check media
        let media = &db.media_objects[0];
        assert_eq!(media.handle, "_m001");
        assert_eq!(media.gramps_id, "M0000");
        assert_eq!(media.path, "photos/harry_meowser.jpg");
        assert_eq!(media.mime.as_deref(), Some("image/jpeg"));

        // Check repository
        let repo = &db.repositories[0];
        assert_eq!(repo.handle, "_r001");
        assert_eq!(repo.gramps_id, "R0000");
        assert_eq!(repo.name, "Whiskerton Historical Archive");
        assert_eq!(repo.repo_type.as_deref(), Some("Archive"));

        // Check notes
        let note0 = &db.notes[0];
        assert_eq!(note0.handle, "_n001");
        assert_eq!(note0.gramps_id, "N0000");
        assert_eq!(note0.note_type, "General");
        assert_eq!(
            note0.text,
            "This is a biographical note about Harry Meowser."
        );
    }

    #[test]
    fn test_parse_broken_malformed_xml() {
        let result = parse_file(&fixture_path("broken.gramps"));
        // Should error because the file has an unclosed <note> element
        assert!(result.is_err(), "Expected parse error for malformed XML");
        let err = result.unwrap_err();
        assert!(
            matches!(&err, Error::XmlParse { .. }),
            "Expected XmlParse error, got: {:?}",
            err
        );
    }

    // -----------------------------------------------------------------------
    // Edge-case tests for <rel> element
    // -----------------------------------------------------------------------

    /// Parse an inline XML string and return the database, using the same
    /// reader configuration as parse_file.
    fn parse_xml_str(xml: &str) -> GrampsDatabase {
        let mut reader = Reader::from_str(xml);
        reader.config_mut().trim_text(true);
        reader.config_mut().expand_empty_elements = true;

        let mut db = GrampsDatabase::new();
        let mut buf = Vec::new();
        let mut st = ParseState::new();

        loop {
            match reader.read_event_into(&mut buf) {
                Ok(XmlEvent::Start(ref e)) => {
                    let tag_name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                    handle_start(&tag_name, e, &mut st);
                }
                Ok(XmlEvent::Empty(ref e)) => {
                    let tag_name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                    handle_empty(&tag_name, e, &mut st);
                }
                Ok(XmlEvent::Text(ref e)) => {
                    let text = e.unescape().unwrap_or_default().to_string();
                    let trimmed = text.trim().to_string();
                    if !trimmed.is_empty() {
                        handle_text(trimmed, &mut st);
                    }
                }
                Ok(XmlEvent::End(ref e)) => {
                    let tag_name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                    handle_end(&tag_name, &mut db, &mut st);
                }
                Ok(XmlEvent::Eof) => break,
                _ => {}
            }
            buf.clear();
        }

        db
    }

    #[test]
    fn test_rel_outside_family_is_ignored() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<database xmlns="http://gramps-project.org/xml/1.7.1/">
  <families>
    <rel type="Married"/>
    <family handle="_f001" id="F0000" change="1704067200">
      <father hlink="_p001"/>
      <mother hlink="_p002"/>
    </family>
  </families>
</database>"#;

        let db = parse_xml_str(xml);
        assert_eq!(db.families.len(), 1, "expected 1 family");
        // The <rel> before <family> should not set rel_type on the family
        assert_eq!(db.families[0].rel_type, "", "rel_type should be empty");
    }

    #[test]
    fn test_rel_without_type_falls_back_to_empty() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<database xmlns="http://gramps-project.org/xml/1.7.1/">
  <families>
    <family handle="_f001" id="F0000" change="1704067200">
      <rel/>
      <father hlink="_p001"/>
      <mother hlink="_p002"/>
    </family>
  </families>
</database>"#;

        let db = parse_xml_str(xml);
        assert_eq!(db.families.len(), 1, "expected 1 family");
        // <rel> without a type attribute should leave rel_type as empty string
        assert_eq!(db.families[0].rel_type, "", "rel_type should be empty");
    }

    #[test]
    fn test_family_without_rel_has_empty_rel_type() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<database xmlns="http://gramps-project.org/xml/1.7.1/">
  <families>
    <family handle="_f001" id="F0000" change="1704067200">
      <father hlink="_p001"/>
      <mother hlink="_p002"/>
    </family>
  </families>
</database>"#;

        let db = parse_xml_str(xml);
        assert_eq!(db.families.len(), 1, "expected 1 family");
        // DTD says rel? (zero or one); a family with no rel should have empty rel_type
        assert_eq!(db.families[0].rel_type, "", "rel_type should be empty");
    }

    // -----------------------------------------------------------------------
    // Name display fallback + type attribute
    // -----------------------------------------------------------------------

    #[test]
    fn name_without_display_attr_falls_back_to_first_surname() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<database xmlns="http://gramps-project.org/xml/1.7.1/">
  <people>
    <person handle="_p001" id="I0000" change="1704067200">
      <name type="Birth Name">
        <first>Harry</first>
        <surname>Meowser</surname>
      </name>
    </person>
  </people>
</database>"#;

        let db = parse_xml_str(xml);
        assert_eq!(db.people.len(), 1);
        assert_eq!(db.people[0].names[0].display_name, "Harry Meowser");
    }

    #[test]
    fn name_type_attribute_is_parsed() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<database xmlns="http://gramps-project.org/xml/1.7.1/">
  <people>
    <person handle="_p001" id="I0000" change="1704067200">
      <name type="Birth Name">
        <first>Harry</first>
        <surname>Meowser</surname>
      </name>
    </person>
  </people>
</database>"#;

        let db = parse_xml_str(xml);
        assert_eq!(
            db.people[0].names[0].name_type.as_deref(),
            Some("Birth Name")
        );
    }

    #[test]
    fn name_with_display_attr_prefers_attr() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<database xmlns="http://gramps-project.org/xml/1.7.1/">
  <people>
    <person handle="_p001" id="I0000" change="1704067200">
      <name display="H. M.">
        <first>Harry</first>
        <surname>Meowser</surname>
      </name>
    </person>
  </people>
</database>"#;

        let db = parse_xml_str(xml);
        assert_eq!(db.people[0].names[0].display_name, "H. M.");
    }

    #[test]
    fn name_fallback_joins_only_first_or_only_surname() {
        let xml_first = r#"<?xml version="1.0" encoding="UTF-8"?>
<database xmlns="http://gramps-project.org/xml/1.7.1/">
  <people>
    <person handle="_p001" id="I0000" change="1704067200">
      <name>
        <first>Cher</first>
      </name>
    </person>
  </people>
</database>"#;

        let db = parse_xml_str(xml_first);
        assert_eq!(db.people[0].names[0].display_name, "Cher");
    }

    // -----------------------------------------------------------------------
    // Place name/type attribute parsing
    // -----------------------------------------------------------------------

    #[test]
    fn pname_value_attribute_is_parsed() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<database xmlns="http://gramps-project.org/xml/1.7.1/">
  <places>
    <placeobj handle="_pl001" id="P0000" change="1704067200">
      <pname value="England"/>
    </placeobj>
  </places>
</database>"#;

        let db = parse_xml_str(xml);
        assert_eq!(db.places.len(), 1);
        assert_eq!(db.places[0].name, "England");
    }

    #[test]
    fn placeobj_type_attribute_is_parsed() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<database xmlns="http://gramps-project.org/xml/1.7.1/">
  <places>
    <placeobj handle="_pl001" id="P0000" change="1704067200" type="Country">
      <pname value="England"/>
    </placeobj>
  </places>
</database>"#;

        let db = parse_xml_str(xml);
        assert_eq!(db.places.len(), 1);
        assert_eq!(db.places[0].place_type.as_deref(), Some("Country"));
    }

    #[test]
    fn ptype_text_still_fills_when_no_attribute() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<database xmlns="http://gramps-project.org/xml/1.7.1/">
  <places>
    <placeobj handle="_pl001" id="P0000" change="1704067200">
      <ptype>City</ptype>
      <pname value="Whiskerton"/>
    </placeobj>
  </places>
</database>"#;

        let db = parse_xml_str(xml);
        assert_eq!(db.places.len(), 1);
        assert_eq!(db.places[0].place_type.as_deref(), Some("City"));
    }

    #[test]
    fn pname_text_still_wins_when_attr_and_text_both_present() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<database xmlns="http://gramps-project.org/xml/1.7.1/">
  <places>
    <placeobj handle="_pl001" id="P0000" change="1704067200">
      <pname value="England">
        <value>Whiskerton</value>
      </pname>
    </placeobj>
  </places>
</database>"#;

        let db = parse_xml_str(xml);
        assert_eq!(db.places[0].name, "Whiskerton");
    }

    // -----------------------------------------------------------------------
    // Note type attribute parsing
    // -----------------------------------------------------------------------

    #[test]
    fn note_type_attribute_is_parsed() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<database xmlns="http://gramps-project.org/xml/1.7.1/">
  <notes>
    <note handle="_n001" id="N0000" change="1704067200" type="Person Note">
      <text>A biographical note.</text>
    </note>
  </notes>
</database>"#;

        let db = parse_xml_str(xml);
        assert_eq!(db.notes.len(), 1);
        assert_eq!(db.notes[0].note_type, "Person Note");
    }

    #[test]
    fn notetype_text_fills_when_no_attribute() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<database xmlns="http://gramps-project.org/xml/1.7.1/">
  <notes>
    <note handle="_n001" id="N0000" change="1704067200">
      <notetype>General</notetype>
      <text>A biographical note.</text>
    </note>
  </notes>
</database>"#;

        let db = parse_xml_str(xml);
        assert_eq!(db.notes.len(), 1);
        assert_eq!(db.notes[0].note_type, "General");
    }

    #[test]
    fn note_with_neither_has_empty_type() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<database xmlns="http://gramps-project.org/xml/1.7.1/">
  <notes>
    <note handle="_n001" id="N0000" change="1704067200">
      <text>Untyped note.</text>
    </note>
  </notes>
</database>"#;

        let db = parse_xml_str(xml);
        assert_eq!(db.notes.len(), 1);
        // A missing type attribute / <notetype> is not an error: the field
        // stays empty and no warning is emitted.
        assert_eq!(db.notes[0].note_type, "");
    }

    // -----------------------------------------------------------------------
    // Event year parsing (dateval val attr + <syear> fallback)
    // -----------------------------------------------------------------------

    #[test]
    fn dateval_full_iso_parses_year() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<database xmlns="http://gramps-project.org/xml/1.7.1/">
  <events>
    <event handle="_e001" id="E0000" change="1704067200">
      <type>Birth</type>
      <dateval val="2000-03-03"/>
    </event>
  </events>
</database>"#;

        let db = parse_xml_str(xml);
        assert_eq!(db.events.len(), 1);
        let date = db.events[0].date.as_ref().unwrap();
        assert_eq!(date.raw, "2000-03-03");
        assert_eq!(date.year, Some(2000));
    }

    #[test]
    fn dateval_partial_date_parses_year() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<database xmlns="http://gramps-project.org/xml/1.7.1/">
  <events>
    <event handle="_e001" id="E0000" change="1704067200">
      <type>Birth</type>
      <dateval val="2000-03"/>
    </event>
  </events>
</database>"#;

        let db = parse_xml_str(xml);
        assert_eq!(db.events.len(), 1);
        // chrono rejects "2000-03" (no lax parser in 0.4), so the digit scan
        // must pick up the leading year.
        assert_eq!(db.events[0].date.as_ref().unwrap().year, Some(2000));
    }

    #[test]
    fn dateval_free_text_parses_leading_year() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<database xmlns="http://gramps-project.org/xml/1.7.1/">
  <events>
    <event handle="_e001" id="E0000" change="1704067200">
      <type>Birth</type>
      <dateval val="about 1800"/>
    </event>
  </events>
</database>"#;

        let db = parse_xml_str(xml);
        assert_eq!(db.events.len(), 1);
        assert_eq!(db.events[0].date.as_ref().unwrap().year, Some(1800));
    }

    #[test]
    fn dateval_syear_fallback() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<database xmlns="http://gramps-project.org/xml/1.7.1/">
  <events>
    <event handle="_e001" id="E0000" change="1704067200">
      <type>Birth</type>
      <dateval val="">
        <dateyear>
          <syear>1867</syear>
        </dateyear>
      </dateval>
    </event>
  </events>
</database>"#;

        let db = parse_xml_str(xml);
        assert_eq!(db.events.len(), 1);
        let date = db.events[0].date.as_ref().unwrap();
        // No usable val attribute: the year must survive via <syear>.
        assert_eq!(date.raw, "");
        assert_eq!(date.year, Some(1867));
    }

    #[test]
    fn dateval_no_year_is_none() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<database xmlns="http://gramps-project.org/xml/1.7.1/">
  <events>
    <event handle="_e001" id="E0000" change="1704067200">
      <type>Birth</type>
      <dateval val="unknown"/>
    </event>
    <event handle="_e002" id="E0001" change="1704067200">
      <type>Death</type>
      <dateval/>
    </event>
  </events>
</database>"#;

        let db = parse_xml_str(xml);
        assert_eq!(db.events.len(), 2);
        // Free text with no digits, and a missing val attribute entirely,
        // both yield no year (sorts last; raw string still displayed).
        assert_eq!(db.events[0].date.as_ref().unwrap().year, None);
        assert_eq!(db.events[1].date.as_ref().unwrap().year, None);
    }

    proptest::proptest! {
        /// The digit-scan invariant: any 4-digit year survives both bare and
        /// full-ISO encodings, and non-numeric strings yield None.
        #[test]
        fn parse_year_invariant(year in 1000i32..=2999) {
            assert_eq!(parse_year(&format!("{year}")), Some(year));
            assert_eq!(parse_year(&format!("{year}-06-15")), Some(year));
            assert_eq!(parse_year(""), None);
            assert_eq!(parse_year("unknown"), None);
        }
    }
}
