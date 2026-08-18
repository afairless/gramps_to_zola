# Gramps-to-Zola: Architecture & Implementation Plan

## Overview

A Rust CLI tool that reads a Gramps XML file (`.gramps`) and produces a Zola static website with interlinked pages for every genealogy object. **Phase 1 concerns structure only** — correct pages, correct links, correct indexes. Content styling, search, and rich media rendering are deferred.

**Scope (Phase 1):** All 8 Gramps object types, two-pass cross-reference resolution with bidirectional links, complete Zola project scaffolding, per-type templates, and end-to-end tests. Media files are copied into `static/media/`; media path resolution is relative to the `.gramps` source file.

## Design Decisions

| Decision | Choice | Rationale |
|---|---|---|
| XML parser | `quick-xml` (manual `Reader`) | Precise control over element ordering; descriptive error messages with XML position |
| Templating | Zola built-in `_index.md` + Tera templates (embedded as `const &str`) | Self-contained; no external theme dependency; 10 templates (1 home, 1 section, 8 per-type item pages) |
| Media handling | Copy referenced files into `static/media/` | Site remains self-contained and portable; paths resolved relative to `.gramps` source directory |
| Link labels | Bare gramps ID for cross-references (e.g. `[I0001](/people/i0001/)`); name + ID for index lists (e.g. `Harry Meowser (I0000)`) | Cross-refs: compact and unambiguous; index lists: scannable. Structured data rendered by Tera from frontmatter |
| Link rendering | Tera templates render HTML `<a>` tags directly from `[extra.links]` / `[extra.referenced_by]` frontmatter | No link logic in Rust string formatting; Markdown body reserved for free-text content (note bodies) only |
| Bidirectional links | Two-pass: parse → build reverse-index → generate | Ensures every `hlink` produces a reciprocal link on the target page |
| Cross-reference storage | `ObjectRef { object_type, index }` — stable, `Copy`, lifetime-free index into typed `Vec`s | Avoids borrow-checker complexity of `HashMap<String, &Person>` references |
| Zola project init | Run `zola init` to produce the canonical skeleton; overlay `zola.toml`, templates, and category content dirs | Canonical skeleton from installed Zola (auto-picks up `sass/`, `themes/`, future dirs); `zola` binary must be on `$PATH` at runtime (≥ 0.23.x) |
| Error handling | Structured errors via `thiserror`; `anyhow` for top-level `main` convenience | Precise error messages with context; explicit handling of parse errors, missing cross-references, and I/O failures |
| Logging | `log` + `env_logger`; `--verbose` flag controls verbosity | Standard Rust logging; Info = stage transitions, Debug = per-object processing, Trace = XML element details |
| Output directory | Error if non-empty unless `--force` is passed | Prevents accidental overwrite of user data |

## Module Architecture

```
gramps_to_zola/
├── Cargo.toml
├── src/
│   ├── main.rs              # CLI entry point + orchestration
│   ├── cli.rs               # Argument parsing (clap)
│   ├── error.rs             # Structured error types (thiserror)
│   ├── model.rs             # Data types for all 8 object categories + metadata
│   ├── parser.rs            # Gramps XML → in-memory model
│   ├── index.rs             # Cross-reference resolution & reverse-link building
│   ├── zola_init.rs         # Zola project scaffolding: `zola init` + overlay (zola.toml, templates, content dirs, media copying)
│   ├── generator/
│   │   ├── mod.rs           # Generator dispatch + frontmatter serialization helpers
│   │   ├── person.rs        # Person pages
│   │   ├── family.rs        # Family pages
│   │   ├── event.rs         # Event pages
│   │   ├── place.rs         # Place pages
│   │   ├── source.rs        # Source pages
│   │   ├── media.rs         # Media object pages
│   │   ├── repository.rs    # Repository pages
│   │   ├── note.rs          # Note pages
│   │   └── home.rs          # Home page
│   └── templates.rs         # Tera template strings (embedded, const &str)
├── tests/
│   ├── fixtures/
│   │   ├── minimal.gramps   # Complete .gramps covering all 8 types with cross-references
│   │   └── broken.gramps    # Dangling references, missing files, malformed XML
│   └── integration.rs       # End-to-end pipeline tests
└── docs/
    └── research/
        └── gramps-to-zola-plan.md   # This document
```

## Module Responsibilities

### 1. `model.rs` — Data Types

Defines one struct per Gramps object type, plus shared enums/types. All structs derive `Debug, Clone`.

```rust
use std::collections::HashMap;
use std::path::PathBuf;

// ---------------------------------------------------------------------------
// Enums & shared small types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Gender { Male, Female, Unknown, Other }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum ObjectType { Person, Family, Event, Place, Source, Media, Repository, Note }

/// A stable, lifetime-free reference to any object in a GrampsDatabase.
/// The `index` field is the position in the type-specific `Vec` (e.g. `db.people[obj_ref.index]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct ObjectRef {
    object_type: ObjectType,
    index: usize,
}

#[derive(Debug, Clone)]
struct EventRef {
    handle: String,           // hlink → Event (resolved by index)
    role: Option<String>,     // "Primary", "Family", "Witness", …
}

#[derive(Debug, Clone)]
struct ChildRef {
    handle: String,           // hlink → Person
    father_rel: Option<String>,  // "Birth", "Adopted", …
    mother_rel: Option<String>,
}

#[derive(Debug, Clone)]
struct DateVal {
    raw: String,              // Original date string from XML ("1867-03-15", "about 1800")
    year: Option<i32>,        // Best-effort parsed year for sorting; None when unparseable
}

#[derive(Debug, Clone)]
struct Name {
    name_type: Option<String>,  // "Birth Name", "Married Name", …
    first_name: Option<String>,
    surname: Option<String>,
    call_name: Option<String>,
    suffix: Option<String>,
    title: Option<String>,
    display_name: String,       // Prefer Gramps "sort"/"display" value, else constructed
}

// ---------------------------------------------------------------------------
// Object structs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct Person {
    handle: String,            // "_103e398e0c429cd558cc4da8e35"
    gramps_id: String,         // "I0000"
    gender: Gender,
    names: Vec<Name>,
    event_refs: Vec<EventRef>,
    child_of: Vec<String>,     // hlink → Family
    parent_in: Vec<String>,    // hlink → Family
    note_refs: Vec<String>,
    media_refs: Vec<String>,
    // Deferred (Phase 2+): attributes, urls, citations, tags, LDS ordinances
}

#[derive(Debug, Clone)]
struct Family {
    handle: String,
    gramps_id: String,         // "F0000"
    rel_type: String,          // "Married", "Unmarried", …
    father: Option<String>,    // hlink → Person
    mother: Option<String>,    // hlink → Person
    child_refs: Vec<ChildRef>,
    event_refs: Vec<EventRef>,
    note_refs: Vec<String>,
    media_refs: Vec<String>,
}

#[derive(Debug, Clone)]
struct Event {
    handle: String,
    gramps_id: String,         // "E0000"
    event_type: String,        // "Birth", "Death", "Marriage", …
    date: Option<DateVal>,
    place: Option<String>,     // hlink → Place
    description: Option<String>,
    note_refs: Vec<String>,
    media_refs: Vec<String>,
}

#[derive(Debug, Clone)]
struct Place {
    handle: String,
    gramps_id: String,         // "P0000"
    place_type: Option<String>, // "Country", "City", …
    name: String,              // primary pname value
    parent: Option<String>,    // hlink → parent Place (placeref)
    note_refs: Vec<String>,
    media_refs: Vec<String>,
    // Deferred: alternative names, name history, coordinates
}

#[derive(Debug, Clone)]
struct Source {
    handle: String,
    gramps_id: String,
    title: String,
    author: Option<String>,
    publication_info: Option<String>,
    abbreviation: Option<String>,
    repository: Option<String>, // hlink → Repository (reporef)
    note_refs: Vec<String>,
    media_refs: Vec<String>,
}

#[derive(Debug, Clone)]
struct MediaObject {
    handle: String,
    gramps_id: String,
    path: String,              // src attribute (resolved relative to .gramps dir at copy time)
    mime: Option<String>,
    description: Option<String>,
    note_refs: Vec<String>,
}

#[derive(Debug, Clone)]
struct Repository {
    handle: String,
    gramps_id: String,
    name: String,              // rname
    repo_type: Option<String>,
    address: Option<String>,
    url: Option<String>,
    note_refs: Vec<String>,
}

#[derive(Debug, Clone)]
struct Note {
    handle: String,
    gramps_id: String,
    note_type: String,         // "General", "Research", "Transcript", …
    text: String,
    // Leaf node: no cross-references in Phase 1.
}

// ---------------------------------------------------------------------------
// Top-level database
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct GrampsDatabase {
    people: Vec<Person>,
    families: Vec<Family>,
    events: Vec<Event>,
    places: Vec<Place>,
    sources: Vec<Source>,
    media_objects: Vec<MediaObject>,
    repositories: Vec<Repository>,
    notes: Vec<Note>,
}

impl GrampsDatabase {
    /// Look up the gramps_id for any ObjectRef.
    fn gramps_id(&self, r: ObjectRef) -> &str {
        match r.object_type {
            ObjectType::Person     => &self.people[r.index].gramps_id,
            ObjectType::Family     => &self.families[r.index].gramps_id,
            ObjectType::Event      => &self.events[r.index].gramps_id,
            ObjectType::Place      => &self.places[r.index].gramps_id,
            ObjectType::Source     => &self.sources[r.index].gramps_id,
            ObjectType::Media      => &self.media_objects[r.index].gramps_id,
            ObjectType::Repository => &self.repositories[r.index].gramps_id,
            ObjectType::Note       => &self.notes[r.index].gramps_id,
        }
    }
}

// ---------------------------------------------------------------------------
// Parse-time metadata (provenance)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct ObjectCounts {
    people: usize,
    families: usize,
    events: usize,
    places: usize,
    sources: usize,
    media: usize,
    repositories: usize,
    notes: usize,
}

#[derive(Debug, Clone)]
struct ParseMetadata {
    source_path: PathBuf,
    parsed_at: chrono::DateTime<chrono::Utc>,
    gramps_xml_version: Option<String>,
    counts: ObjectCounts,
}
```

### 2. `error.rs` — Error Types

Structured errors using `thiserror`. The crate's public `Error` enum covers all failure modes.

```rust
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("XML parse error at {location}: {message}")]
    XmlParse {
        location: String,        // e.g. "line 42 column 17"
        message: String,
    },

    #[error("Missing required field '{field}' on {object_type} '{gramps_id}'")]
    MissingField {
        object_type: String,
        gramps_id: String,
        field: &'static str,
    },

    #[error("Output directory '{path}' already exists and is non-empty. Use --force to overwrite.")]
    OutputDirExists { path: String },

    #[error("{0}")]
    Other(String),
}
```

The parser converts `quick_xml::Error` into `Error::XmlParse` with position information obtained from the reader's `buffer_position()` or byte offset. Top-level `main` uses `anyhow::Result` to wrap `Error` with context (file path, stage name).

### 3. `parser.rs` — XML Parsing

- Uses `quick-xml::Reader` with **manual pull-based parsing** (no serde deserialization), because some elements (`<eventref>`, `<childof>`, `<parentin>`) are interspersed with other child elements in arbitrary order.
- **Configuration:** `Reader::config_mut().trim_text(true)` for normalized whitespace; `expand_empty_elements(true)`. No DTD/entity expansion enabled (default — safe).
- Validates the root element is `<database>` (optionally capturing the `xmlns` namespace attribute for provenance). Supports Gramps XML 1.7.1 default namespace — elements have no prefix, `BytesStart::local_name()` returns the bare tag name directly.
- For each of the 8 categories (identified by their container elements: `<people>`, `<families>`, `<events>`, `<places>`, `<sources>`, `<objects>` (media), `<repositories>`, `<notes>`), iterates child elements and constructs the corresponding `model` struct.
- **Validation:** Required fields (`handle`, `gramps_id`) must be present — missing → `Error::MissingField`. Optional fields become `None` or empty `Vec`. Unknown child elements within a known object are logged (`warn!`) and skipped.
- Handles optional categories gracefully (absent container elements → empty `Vec`).
- **Return value:** `(GrampsDatabase, ParseMetadata)` — both the parsed objects and provenance metadata (source path, timestamp, XML version, per-category counts).

### 4. `index.rs` — Cross-Reference Resolution

Builds lookup structures and a reverse-link map using `ObjectRef` for stable, lifetime-free references.

```rust
struct ResolvedIndex {
    /// Every handle → its ObjectRef (across all 8 types).
    by_handle: HashMap<String, ObjectRef>,

    /// Forward links: source → list of (target, relationship_label).
    forward: HashMap<ObjectRef, Vec<(ObjectRef, String)>>,

    /// Reverse links: target → list of (source, relationship_label).
    reverse: HashMap<ObjectRef, Vec<(ObjectRef, String)>>,
}

/// A warning about a dangling cross-reference or other non-fatal issue.
struct IndexWarning {
    source: ObjectRef,
    missing_handle: String,
    context: String,  // e.g. "event_ref", "child_of"
}
```

**Algorithm:**

1. Insert every object's `handle` into `by_handle → ObjectRef { object_type, index }`.
2. For each object, iterate its cross-reference fields (all `*_refs`, `hlink` attrs, etc.) and resolve each handle via `by_handle`. If found, emit `(source_ref, target_ref, label)` into `forward`. If **not** found, emit an `IndexWarning` (dangling reference — logged but does not halt generation).
3. From `forward`, invert to build `reverse`: every `(s, t, label)` becomes `(t, s, label)` in `reverse`.

**Signature:** `fn build_index(db: &GrampsDatabase) -> (ResolvedIndex, Vec<IndexWarning>)`

Pages then use `forward` for outgoing links and `reverse` for "Referenced by" links. The `GrampsDatabase::gramps_id()` helper converts any `ObjectRef` back to a displayable Gramps ID for URL slug generation.

### 5. `zola_init.rs` — Zola Project Scaffolding

Generates a complete, self-contained Zola project by running `zola init
--force` in the output directory (canonical skeleton from the installed
Zola version) and overlaying the custom config and content on top:

```
<output_dir>/
├── zola.toml
├── sass/                   # from zola init skeleton
├── themes/                 # from zola init skeleton
├── templates/
│   ├── index.html          # Home page template
│   ├── section.html        # Section index template (shared by all 8 categories)
│   ├── person.html         # Person item page
│   ├── family.html         # Family item page
│   ├── event.html          # Event item page
│   ├── place.html          # Place item page
│   ├── source.html         # Source item page
│   ├── media.html          # MediaObject item page
│   ├── repository.html     # Repository item page
│   └── note.html           # Note item page
├── static/
│   └── media/              # Copied media files
└── content/
    ├── _index.md            # Home page (links to all indexes + generator metadata)
    ├── people/
    │   ├── _index.md        # Sorted list of all people
    │   ├── i0000.md
    │   ├── i0001.md
    │   └── ...
    ├── families/
    │   ├── _index.md
    │   ├── f0000.md
    │   └── ...
    ├── events/
    ├── places/
    ├── sources/
    ├── media/
    ├── repositories/
    └── notes/
```

**Templates:** Stored as `const &str` constants in `templates.rs`, written to `<output>/templates/` during scaffolding.

- **`index.html`** (home): Site title, generator provenance metadata, list of links to the 8 section indexes with object counts.
- **`section.html`** (shared section index): Renders `{{ section.content | safe }}` — the generator writes a sorted Markdown link list into `_index.md`, giving full control over sort order without relying on Zola's built-in `sort_by`.
- **Per-type item templates** (`person.html`, `family.html`, etc.): Each renders:
  1. Navigation breadcrumb (Home · Category Index)
  2. Object title and a `<dl>` of properties from `{{ page.extra.properties }}`
  3. "Links" section iterating `{{ page.extra.links }}` grouped by category → `<a>` tags
  4. "Referenced by" section iterating `{{ page.extra.referenced_by }}` → `<a>` tags
  5. `{{ page.content | safe }}` for free-text content (note body; empty for most types)

All 10 templates follow the same skeleton; per-type variations are limited to the `<dl>` property list and which link categories appear.

**zola.toml** (written over the `zola init` skeleton) includes generator
provenance:

```toml
base_url = ""
title = "Family Genealogy"
compile_sass = false
build_search_index = false

[extra.generator]
tool = "gramps_to_zola"
version = "0.1.0"
parsed_at = "2025-01-01T12:00:00Z"
source_file = "family.gramps"
gramps_xml_version = "1.7.1"
counts = { people = 42, families = 15, events = 120, places = 30, sources = 5, media = 12, repositories = 1, notes = 50 }
```

**Media copying:** For each `MediaObject`, the `src` attribute is resolved relative to the directory containing the `.gramps` input file. Only relative paths whose canonical path stays within the source directory are copied (path traversal prevention — `..` segments and absolute paths are rejected with a warning). Missing files are skipped with a `warn!` log and do not halt generation.

### 6. `generator/` — Page Generation

Each sub-module generates:

- One `_index.md` for its category (containing a sorted Markdown link list).
- One `*.md` file per item in that category.

**Sort order for section index pages:**

| Category | Sort key |
|---|---|
| People | `surname` → `first_name` → `gramps_id` |
| Families | `gramps_id` |
| Events | `date.year` (None sorts last) → `gramps_id` |
| Places | `name` (case-insensitive) → `gramps_id` |
| Sources | `title` → `gramps_id` |
| Media | `gramps_id` |
| Repositories | `name` → `gramps_id` |
| Notes | `gramps_id` |

The generator writes links into `_index.md` in this sorted order; `section.html` renders `section.content` to preserve that order.

**Item page content (properties displayed in `<dl>`):**

| Type | Properties shown |
|---|---|
| Person | Gender, birth date & place (from first Birth event), death date & place (from first Death event), all names with type labels |
| Family | Rel type, father (ID link), mother (ID link), children (ID links) |
| Event | Event type, date, place, description |
| Place | Place type, name, parent place (if any) |
| Source | Author, publication info, abbreviation |
| MediaObject | MIME type, description |
| Repository | Type, address, URL |
| Note | Note type; `text` goes into Markdown body as `{{ page.content | safe }}` |

**Frontmatter format (example: content/people/i0000.md):**

```markdown
+++
title = "Harry Meowser"
gramps_id = "I0000"
template = "person.html"

[extra.properties]
gender = "Male"
birth = "1867-03-15"
death = "1934-01-02"

[extra.links]
families = [{ id = "F0000", label = "F0000", url = "/families/f0000/" }]
events = [{ id = "E0000", label = "E0000", url = "/events/e0000/" }]
notes = [{ id = "N0002", label = "N0002", url = "/notes/n0002/" }]
media = []

[extra.referenced_by]
families = [{ id = "F0000", label = "F0000", url = "/families/f0000/" }]
people = []
+++
```

The generator serializes `extra` using the `toml` crate to guarantee valid TOML output. Zola's reserved frontmatter keys (`title`, `date`, `slug`, `weight`, `taxonomies`, `template`, etc.) are never placed under `extra` — all custom fields live in `extra.*` which is entirely user-namespace and conflict-free.

**Cross-reference link labels** use the bare gramps ID (`"F0000"`), as specified in the design decisions. **Section index lists** use display name + gramps ID (`"Harry Meowser (I0000)"`) for scannability — this is the only place the full name appears in a navigation list, not in a cross-reference link.

### 7. `templates.rs` — Embedded Tera Templates

Stores all 10 Zola templates as `&'static str` constants. These are written to `<output>/templates/` during scaffolding. The templates work against the frontmatter structure defined in the generator section — all logic lives in Tera `{% for %}` / `{% if %}` blocks, not in Rust string formatting.

### 8. `cli.rs` — CLI Interface

Uses `clap` v4:

```
gramps_to_zola 0.1.0
Converts a Gramps XML file into a Zola static website.

USAGE:
    gramps_to_zola [OPTIONS] <INPUT> <OUTPUT>

ARGS:
    <INPUT>     Path to the .gramps XML file
    <OUTPUT>    Output directory for the Zola project

OPTIONS:
    --title <TITLE>         Site title [default: "Family Genealogy"]
    --no-media              Skip copying media files
    --force                 Overwrite an existing non-empty output directory
    -v, --verbose...        Increase verbosity (repeatable: -v info, -vv debug, -vvv trace)
    -h, --help              Print help
    -V, --version           Print version
```

The `--theme` flag from the original draft is **deferred to Phase 2** — external Zola theme ingestion adds network and format-matching complexity outside Phase 1's structural scope.

### 9. `main.rs` — Orchestration

```rust
fn main() -> anyhow::Result<()> {
    let args = Cli::parse();
    init_logging(args.verbose);

    // --- Stage 1: Ingestion (validate, do not transform) ---
    let (db, metadata) = parser::parse_file(&args.input)?;
    info!("Parsed {} objects from {}", metadata.counts.total(), args.input.display());

    // --- Stage 2: Transformation (build indexes) ---
    let (idx, warnings) = index::build_index(&db);
    for w in &warnings {
        warn!("Dangling reference: {} referenced handle {} ({})",
              db.gramps_id(w.source), w.missing_handle, w.context);
    }

    // --- Stage 3: Output (scaffold + generate + copy media) ---
    zola_init::scaffold(&args.output, &args.title, &metadata, args.force)?;

    let gen = generator::Generator::new(&db, &idx, &args.output);
    gen.generate_home(&metadata)?;
    gen.generate_people()?;
    gen.generate_families()?;
    gen.generate_events()?;
    gen.generate_places()?;
    gen.generate_sources()?;
    gen.generate_media()?;
    gen.generate_repositories()?;
    gen.generate_notes()?;

    if !args.no_media {
        zola_init::copy_media(&db, &args.input, &args.output)?;
    }

    info!("Done. Run `zola serve` in {} to preview.", args.output.display());
    Ok(())
}
```

Each stage produces data that the next stage consumes with an explicit, documented contract (see Data Contracts below).

## Data Flow

```
.gramps file
    │
    ▼
[parser.rs] ─── quick-xml Reader ───► (GrampsDatabase, ParseMetadata)
    │                                    validated but untransformed
    │                                    provenance recorded
    ▼
[index.rs] ─── builds by_handle + forward/reverse ObjectRef maps
    │            dangling references → warnings (logged, excluded from maps)
    │
    ▼
[generator/] ─── for each object type:
    │             1. Compute sort order ──► write _index.md with ordered Markdown list
    │             2. For each item, serialize [extra.properties] + [extra.links]
    │                + [extra.referenced_by] via toml crate ──► write {id}.md
    ▼
[zola_init.rs] ─── run `zola init --force` for the canonical skeleton,
    │               then overlay zola.toml (with [extra.generator] provenance),
    │               templates/*.html, content category dirs, copy media
    │
    ▼
<output_dir>/   ◄── ready for `zola serve` / `zola build`
```

## Data Contracts (Stage Boundaries)

Every stage boundary has an explicit contract. A contract violation is a bug.

| Boundary | Contract |
|---|---|
| **Parser → Index** | All `handle` and `gramps_id` fields are non-empty strings. Cross-reference fields (`event_refs`, `child_of`, …) contain valid handle strings (they may point to absent targets — that's a dangling ref, handled by index). Unknown XML elements within known parent objects are logged and skipped. Parse errors are surfaced as `Error::XmlParse`. |
| **Index → Generator** | Every `ObjectRef` in `forward` and `reverse` maps is valid (points to an existing object in `GrampsDatabase`). Dangling references are excluded from the maps and logged as `IndexWarning`. The `by_handle` map covers every object in the database. The generator never encounters a handle lookup miss for forward/reverse entries. |
| **Generator → Output** | All URLs are valid relative paths. All frontmatter is valid TOML (serialized by the `toml` crate). All template variables referenced in Tera (`page.extra.properties.*`, `page.extra.links.*`, etc.) are present in the frontmatter — the generator supplies every key the template expects, with empty arrays for absent link categories. |

## Link Resolution Walkthrough

Given the sample data, a person page for **Harry Meowser (I0000)** resolves like this:

1. **Forward links** from Harry's `Person` struct:
   - `event_refs` → hlink `_103e399ca…` → `by_handle` lookup → `ObjectRef { type: Event, index: 0 }` → `db.gramps_id(ref)` → **"E0000"** (Birth)
   - `child_of` → hlink `_103e39f0…` → lookup → **"F0000"**
   - `note_refs` → hlink `_103fab59a9…` → lookup → **"N0002"**

2. **Reverse links** from the index: query `reverse[harry_ref]`:
   - `Family` at index 0 has `<childref hlink="_103e398e0c…"/>` → recorded as `(family_ref, harry_ref, "child")` in `forward`, inverted to `(harry_ref, family_ref, "child")` in `reverse`.

3. **Generator builds** `extra.links` (from `forward`) and `extra.referenced_by` (from `reverse`), converting every `ObjectRef` to its gramps_id via `db.gramps_id()`:
   - `extra.links.families = [{ id = "F0000", label = "F0000", url = "/families/f0000/" }]`
   - `extra.links.events = [{ id = "E0000", label = "E0000", url = "/events/e0000/" }]`
   - `extra.links.notes = [{ id = "N0002", label = "N0002", url = "/notes/n0002/" }]`
   - `extra.referenced_by.families = [{ id = "F0000", label = "F0000", url = "/families/f0000/" }]`

4. **Template renders** `{% for link in page.extra.links.families %}<a href="{{ link.url }}">{{ link.label }}</a>{% endfor %}` producing identical bare-ID links on both the Person and Family pages (bidirectional).

## Testing Strategy

### Test Framework

Rust's built-in `cargo test`. Dev-dependencies: `tempfile` (isolated output directories), `assert_cmd` + `predicates` (CLI integration tests).

### Test Fixtures

- **`tests/fixtures/minimal.gramps`** — A hand-crafted `.gramps` file covering all 8 object types with intentional cross-references: one person linked to one family (as child), one event, one note, one place, one source linked to a repository, one media object. Total ~10 objects. Used for deterministic unit and integration tests.
- **`tests/fixtures/broken.gramps`** — Contains: a person referencing a non-existent family handle (dangling ref), a media object with a non-existent source file path, and a malformed XML section. Used for error-handling tests.

### Unit Tests

| Module | What to test |
|---|---|
| `model.rs` | `GrampsDatabase::gramps_id()` returns correct IDs for every `ObjectType`; `ObjectRef` equality, `Copy`, `Hash` invariants |
| `parser.rs` | Parse `minimal.gramps` → assert exact `GrampsDatabase` field values (handle, id, gender, ref lists); absent optional container → empty `Vec`; missing required field → `Error::MissingField` |
| `index.rs` | Given a small manually-constructed `GrampsDatabase`: assert `by_handle` covers all objects; assert `forward`/`reverse` entries match expected (source, target, label); dangling handle → `IndexWarning` emitted, target excluded from maps |
| `zola_init.rs` | Scaffold to a temp dir → assert directory tree matches expected (`zola.toml`, `templates/*.html`, `content/*/_index.md`); assert `zola.toml` contains provenance metadata |
| `generator/*.rs` | For each type: generate a page for a single item → assert `.md` file contains correct `template =`, `title`, `[extra.properties]`, `[extra.links]`, `[extra.referenced_by]`; assert `_index.md` is sorted per the sort-key table |
| `templates.rs` | Each template constant parses successfully with `tera::Tera::one_off()` (smoke test) |
| `cli.rs` | `--force` flag behavior; `--verbose` flag parsing |

### Integration Tests (`tests/integration.rs`)

- **Full pipeline:** Run the tool on `minimal.gramps` with a temp output dir → assert the output tree exists, assert a known page's frontmatter content matches expected (e.g. `content/people/i0000.md`).
- **Idempotency (property-based):** Run the tool twice on the same input/output → diff the output directories; they must be identical.
- **Bidirectional link invariant (property-based):** For every `(s, t, label)` in `forward`, there exists a corresponding `(t, s, label')` in `forward` or the target is of a type that inherently references back (every hlink relationship in Gramps is bidirectional by construction — this test verifies the generator preserves it).

## Security Considerations

| Threat | Mitigation |
|---|---|
| XML entity expansion ("billion laughs") | `quick-xml` does not resolve/expand entities or DTDs by default. We **never enable DTD processing**. The reader is configured with `trim_text(true)` and `expand_empty_elements(true)` only. |
| Path traversal via media `src` | Media paths are resolved relative to the `.gramps` source directory. Paths containing `..` segments or absolute paths are **rejected with a warning** and the media object is skipped. Canonical path resolution (`std::fs::canonicalize`) is used to verify the resolved path stays within the source directory tree. |
| Output directory overwrite | Default behavior: error if output directory exists and is non-empty. `--force` explicitly opts into overwriting. The tool never deletes files outside `<OUTPUT>`. |
| Malformed XML | `quick-xml` errors are caught and wrapped in `Error::XmlParse` with position context. The parser does not panic on unexpected elements — they are logged and skipped. |
| Sensitive data in logs | Verbose logging (`-vv`, `-vvv`) should not dump full object contents (particularly note bodies or personal data fields). Log messages at `info!` and `warn!` level include IDs and counts only. `debug!` includes field summaries. `trace!` may include full field values — documented as unsafe for sensitive data. |
| No network access | The tool reads/writes local files only. No HTTP requests, no telemetry. |

## Dependencies

### Runtime

| Crate | Purpose | Target version |
|---|---|---|
| `clap` | CLI argument parsing (derive API) | 4.x |
| `quick-xml` | XML parsing (manual `Reader`) | 0.37.x |
| `thiserror` | Structured error derive macro | 2.x |
| `anyhow` | Top-level `Result` convenience in `main` | 1.x |
| `log` + `env_logger` | Structured logging, `--verbose` control | 0.4.x / 0.11.x |
| `toml` | Frontmatter serialization (guaranteed valid TOML) | 0.8.x |
| `chrono` | Parse timestamps for `ParseMetadata.parsed_at` | 0.4.x |

### Runtime (binary)

| Binary | Purpose | Minimum version |
|---|---|---|
| `zola` | Project skeleton creation via `zola init --force` | 0.23.x |

### Dev-Dependencies

| Crate | Purpose | Target version |
|---|---|---|
| `tempfile` | Isolated temp directories for tests | 3.x |
| `assert_cmd` | CLI integration tests (run binary, assert output) | 2.x |
| `predicates` | Assertion combinators for `assert_cmd` | 3.x |

## Implementation Steps

Each step is one commit — a single testable unit. Follow the incremental-development workflow: implement → test → verify → commit. Do not start step N+1 until step N is committed with passing tests.

| Step | Module | Deliverables | Commit message |
|---|---|---|---|
| 1 | Project skeleton | `cargo init`, `Cargo.toml` with all deps, `src/main.rs` stub, `src/error.rs` | `chore: scaffold cargo project with dependencies` |
| 2 | `model.rs` | All data types from section 1: structs, enums, `ObjectRef`, `GrampsDatabase`, `GrampsDatabase::gramps_id()`, `DateVal`, `Name`, `ParseMetadata`; unit tests for `gramps_id()` and `ObjectRef` invariants | `feat: define data model and object types` |
| 3 | Test fixtures | `tests/fixtures/minimal.gramps`, `tests/fixtures/broken.gramps` | `test: add gramps xml fixtures` |
| 4 | `parser.rs` | `parse_file(path) -> Result<(GrampsDatabase, ParseMetadata)>`; configure `quick-xml` Reader; parse all 8 categories; handle missing optional fields; unit tests on fixtures | `feat: parse gramps xml into data model` |
| 5 | `index.rs` | `build_index(&db) -> (ResolvedIndex, Vec<IndexWarning>)`; by_handle, forward, reverse maps; dangling ref detection; unit + property tests | `feat: resolve cross-references with reverse-link index` |
| 6 | `templates.rs` | All 10 template string constants; smoke test that each parses with `tera::Tera::one_off()` | `feat: embed zola templates` |
| 7 | `zola_init.rs` | `scaffold(dir, title, metadata, force) -> Result<()>`; run `zola init --force` for the canonical skeleton, overlay custom `zola.toml` with provenance, write templates, create content category dirs; remove stale `config.toml`; `copy_media(db, source_path, dir) -> Result<()>` with path traversal protection; unit tests on temp dirs | `feat: scaffold zola project structure` |
| 8 | `generator/mod.rs` + `generator/home.rs` + `generator/person.rs` | Shared frontmatter serialization helpers (use `toml` crate); home page generator; person index + person item pages; integration test comparing generated `.md` against expected content | `feat: generate home and person pages` |
| 9 | Remaining generators | `family.rs`, `event.rs`, `place.rs`, `source.rs`, `media.rs`, `repository.rs`, `note.rs` — one commit each (or grouped in pairs); each with its own integration test on `minimal.gramps` | Per type, e.g. `feat: generate family pages` |
| 10 | `cli.rs` + `main.rs` | `Cli` struct with clap derive; `init_logging(verbose: u8)`; orchestration as shown in section 9; `--force` handling; integration test (binary exists, `--help` works) | `feat: wire cli and orchestration` |
| 11 | End-to-end tests | Full pipeline on `minimal.gramps`; idempotency test; bidirectional link invariant test (use `assert_cmd`) | `test: end-to-end pipeline tests` |
| 12 | README | Project purpose, quick start, directory structure, usage examples, link to this plan | `docs: readme and usage guide` |

## Performance Assumptions

Phase 1 loads the entire Gramps XML file and all generated pages into memory. This targets databases up to **~50,000 objects** across all categories. A 50K-object `.gramps` file is typically 50–100 MB compressed XML, which fits comfortably in a modern machine's memory (estimated peak ~200–300 MB including index and page buffers). For larger databases, streaming or incremental generation is deferred to Phase 3.

## Open Questions & Future Phases

- **Phase 2**: Rich content — styled HTML with family tree rendering, timeline views, maps for places.
- **Phase 2**: External Zola theme support (`--theme` flag).
- **Phase 2**: Zola shortcodes for recurring patterns (e.g., rendering a date range).
- **Phase 2**: Search via Zola's built-in search index or a client-side solution.
- **Phase 3**: Media thumbnailing, responsive image handling.
- **Phase 3**: Incremental updates — re-generate only changed items when the `.gramps` file is updated; streaming parse for very large databases.

## Gramps XML Object Type Reference

All 8 types and their cross-reference fields:

| Object Type | XML Tag | Cross-References (hlink-based) |
|---|---|---|
| Person | `<person>` | `eventref`, `childof`→Family, `parentin`→Family, `noteref`, `objref`→MediaObject |
| Family | `<family>` | `father`→Person, `mother`→Person, `childref`→Person, `eventref`, `noteref`, `objref` |
| Event | `<event>` | `place`→Place, `noteref`, `objref` |
| Place | `<placeobj>` | `placeref` (parent place), `noteref`, `objref` |
| Source | `<source>` | `reporef`→Repository, `noteref`, `objref` |
| Media Object | `<object>` | `noteref` |
| Repository | `<repository>` | `noteref` |
| Note | `<note>` | (none — leaf node) |
