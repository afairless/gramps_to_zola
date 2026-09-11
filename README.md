# gramps_to_zola

A Rust CLI tool that converts a [Gramps](https://gramps-project.org/) XML
file (`.gramps`) into a complete, self-contained
[Zola](https://www.getzola.org/) static website with interlinked pages for
every genealogy object — people, families, events, places, sources, media,
repositories, and notes.

**The generated site surfaces the full dataset, not just a skeleton.**
People pages carry Birth-Name titles, portraits, every life event with its
role, and family navigation; places show names and types; events and the
site-wide timeline sort chronologically; images render on media and
person pages; an in-Zola search page and a shared layout with a basic
stylesheet round the site out. The tool uses `zola init` during
generation (the `zola` binary must be on `$PATH`, ≥ 0.23.x) and the same
binary to build or serve the resulting site; no Gramps installation is
required.

## Prerequisites

- `zola` binary (≥ 0.23.x) on `$PATH` — used during generation for
  project skeleton creation

## Quick start

```bash
# 1. Build the tool
cargo build --release

# 2. Generate a Zola project from your family tree
./target/release/gramps_to_zola family.gramps ./site

# 3. Preview the site
cd site && zola serve

# Or build it to static HTML
cd site && zola build
```

`zola serve` prints a local URL (default `http://127.0.0.1:1111`) — open it
in a browser to browse the generated site.

The generated `zola.toml` sets `base_url = "/"`, which works for `zola
serve` and for deployments at a domain root. If you deploy under a
subpath (e.g. GitHub Pages at `https://user.github.io/repo/`), set the
real URL in `zola.toml` before building — Zola requires a non-empty
`base_url`.

## Usage

```
gramps_to_zola [OPTIONS] <INPUT> <OUTPUT>

Arguments:
  <INPUT>   Path to the .gramps XML file
  <OUTPUT>  Output directory for the Zola project

Options:
      --title <TITLE>  Site title [default: "Family Genealogy"]
      --no-media       Skip copying media files
      --force          Overwrite an existing non-empty output directory
  -v, --verbose...     Increase verbosity (repeatable: -v info, -vv debug, -vvv trace)
  -h, --help           Print help
  -V, --version        Print version
```

### Examples

```bash
# Custom site title, verbose logging
gramps_to_zola --title "The Meowser Family" -v family.gramps ./site

# Regenerate over an existing output directory
gramps_to_zola --force family.gramps ./site

# Skip copying media files (useful if you only need the page structure)
gramps_to_zola --no-media family.gramps ./site
```

### Behavior notes

- **Output directory safety:** the tool refuses to write into an output
  directory that exists and is non-empty unless `--force` is passed. It
  never deletes anything outside the output directory.
- **Zola version:** `zola init` is run with `--force` inside the output
  directory; the tool requires Zola ≥ 0.23.x (which produces `zola.toml`
  instead of the older `config.toml`).
- **Media files:** relative `src` paths are resolved against the
  directory containing the `.gramps` file and copied into
  `static/media/` (`..` segments and paths escaping that directory are
  rejected). Absolute `src` paths are also copied when the file exists
  and is readable — real Gramps exports record media as absolute paths,
  so this is what makes images actually reach the site. This is the
  tool author's explicit trust-model relaxation for the local-files use
  case: the `.gramps` file declares which local files the generated site
  may publish, so the tool should only be run on `.gramps` files you
  trust. Paths resolving into the site's own `static/media/` directory,
  directories, and missing files are skipped with a warning and never
  halt generation. Media pages render images inline (`<img>`) when the
  MIME type is an image and the file is actually copied; person pages
  render the first referenced image as a portrait. Non-image media stays
  a plain link.
- **Dangling references:** a cross-reference that points to a non-existent
  handle is logged as a warning and simply omitted from the generated
  pages — generation always completes.
- **Idempotent output:** running the tool twice with the same input and
  output produces identical output (the only difference is the run-time
  `parsed_at` timestamp recorded in `zola.toml` provenance), so
  regenerating over an existing site is safe with `--force`.

## What gets generated

```
<output_dir>/
├── zola.toml            # Zola config with [extra.generator] provenance
├── sass/                # Empty (from zola init skeleton)
├── themes/              # Empty (from zola init skeleton)
├── templates/           # 12 Tera templates (11 pages extend base.html)
│   ├── base.html        #   Shared layout: head, style link, nav, footer
│   ├── index.html       #   Home page
│   ├── section.html     #   Shared section index (all 8 categories)
│   ├── person.html      #   + one template per object type
│   ├── family.html
│   ├── event.html
│   ├── place.html
│   ├── source.html
│   ├── media.html
│   ├── repository.html
│   ├── note.html
│   └── search.html      #   Search page (fetches the Zola search index)
├── static/
│   ├── style.css        #   Plain-CSS stylesheet (linked from base.html)
│   └── media/           # Copied media files
└── content/
    ├── _index.md            # Home page: links to all indexes + counts
    ├── people/              # _index.md (sorted list) + i0000.md, ...
    ├── families/
    ├── events/
    ├── places/
    ├── sources/
    ├── media/
    ├── repositories/
    ├── notes/
    ├── timeline/            # _index.md: one bullet per event, in date order
    └── search.md            # Search page (searchable = false)
```

Every page extends `base.html`, which provides the site navigation bar
(Home · People · Families · Events · Places · Sources · Media ·
Repositories · Notes · Timeline · Search), the provenance footer, and the
`/style.css` link. The timeline (`content/timeline/_index.md`) sorts every
event by date year and names the people who participate, with their roles.

Section indexes are sorted (people by surname → first name, events by date
year, places and sources by name/title, everything else by Gramps ID) and
the order is preserved via a Markdown link list rendered by the shared
`section.html` template.

Every page carries structured data in TOML frontmatter:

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
families = [{ id = "F0000", label = "Tom Meowser & Jane Meowser (F0000)", url = "/families/f0000/" }]
events = [{ id = "E0000", label = "Birth of Harry Meowser (E0000)", url = "/events/e0000/" }]

[extra.referenced_by]
families = [{ id = "F0000", label = "Tom Meowser & Jane Meowser (F0000)", url = "/families/f0000/" }]
+++
```

- `[extra.links]` — outgoing cross-references, grouped by object type.
- `[extra.referenced_by]` — pages that link to this one (built from a
  two-pass reverse-link index, so every reference is bidirectional: if
  Harry is linked from a family page, that family appears under
  `referenced_by` on Harry's page).
- **Every cross-reference label is elaborated**: each link and
  referenced-by entry shows a human-language description plus the Gramps
  ID — `Birth of Harry Meowser (E0000)`, `Tom Meowser & Jane Meowser
  (F0000)`, a note preview, a media file name, … — so a viewer can tell
  what is being referred to without clicking through. When the
  description is empty **or equals the Gramps ID** the suffix drops, so
  an unnamed person renders `I0005`, never `I0005 (I0005)`.
- **Item pages carry descriptive titles.** Events name their participants
  (h1: `Birth of Harry Meowser`), notes join the type to a preview
  (`General: This is a biographical note about Harry Meowser.`), and
  families join both parents (`Tom Meowser & Jane Meowser`). A template
  guard renders the `(ID)` chip only when the title differs from the ID,
  so a bare-ID fallback title (an unnamed person, an empty note) never
  duplicates itself.
- Note bodies are rendered as the page's Markdown content
  (`{{ page.content | safe }}`); all other pages have an empty body.
- Person pages add `[extra.portrait]` (first referenced image) and
  `[extra.events]` (every life event with date, place, role, url), plus
  `[extra.family]` with parents/siblings/partners/children when the
  person has family links. Family pages list children as
  `[extra.children]` rows carrying their `fatherrel`/`motherrel`
  relationship text. Media pages add `[extra.image]` when the image is
  actually copied.

## Architecture

The tool is a three-stage pipeline, mirroring the separation between
ingestion, transformation, and output:

```
.gramps file
    │
    ▼
[parser.rs]     quick-xml Reader ──► (GrampsDatabase, ParseMetadata)
    │              validates and records provenance
    ▼
[index.rs]      builds by_handle + forward/reverse ObjectRef maps
    │              dangling references → warnings (excluded from maps)
    ▼
[generator/]    for each object type:
    │              sorted _index.md + per-item {id}.md with TOML frontmatter
    ▼
[zola_init.rs]  zola init --force skeleton + overlay zola.toml, templates/*.html, static/style.css, content dirs, copied media
    │
    ▼
<output_dir/>   ready for `zola serve` / `zola build`
```

| Module | Responsibility |
|---|---|
| `src/model.rs` | Data types for all 8 object categories, `ObjectRef`, `GrampsDatabase` |
| `src/parser.rs` | Gramps XML → in-memory model (manual pull-based `quick-xml` parsing) |
| `src/index.rs` | Cross-reference resolution and reverse-link building |
| `src/generator/` | Home page + section indexes and item pages, incl. `timeline.rs` and `search.rs` |
| `src/templates.rs` | The 12 Tera templates (`base.html` + 11 pages) and `style.css`, embedded as `const` strings |
| `src/zola_init.rs` | Zola project scaffolding: runs `zola init --force`, overlays custom `zola.toml`, templates, `static/style.css`, and content category dirs; media copying; path traversal and self-copy protection |
| `src/cli.rs` / `src/main.rs` | Argument parsing and pipeline orchestration |

Cross-references are stored as `ObjectRef { object_type, index }` — a
stable, copyable index into the typed vectors of `GrampsDatabase` — which
keeps the index and generator layers free of lifetime plumbing.

## Development

```bash
cargo test                 # unit + CLI + end-to-end integration tests
cargo clippy --all-targets --all-features -- -D warnings
cargo fmt --check
```

Integration tests (`tests/integration.rs`) run the compiled binary against
`tests/fixtures/minimal.gramps` (a hand-crafted fixture covering all 8
object types with intentional cross-references) and verify:

- a known page's frontmatter matches the expected content;
- running the pipeline twice yields identical output (idempotency);
- every link on every page is reciprocated by a "referenced by" entry on
  the target page (bidirectional link invariant).

## Security

- The XML reader never expands entities or processes DTDs (no
  "billion laughs" risk).
- The tool reads and writes local files only — no network access.

**Media trust model.** Relative `src` paths are project-relative and stay
sandboxed inside the source directory — `..` segments and canonical paths
that escape it are rejected. Absolute `src` values are treated as *trusted
local paths*: real Gramps exports always record media this way, and copying
them is what makes images reach the site. Because the `.gramps` file
declares which local files the generated site may publish, run the tool
only on `.gramps` files you trust — never on input from an untrusted
source. Absolute paths that resolve into the site's own `static/media/`
directory are skipped (self-copy guard), as are directories and missing
files; all skips are warnings and never halt generation.

## Limitations and future phases

**Done (Phase 2):** search, pictures/images (media pages + person
portraits), the timeline page, family navigation, event roles, and the
shared base layout + basic stylesheet.

Still deferred:

- **Media handling:** thumbnailing; embedding PDF/video (non-image media
  stays a link).
- **Regeneration:** incremental regeneration; streaming parse for very
  large databases.
- **Themes:** external Zola theme support.
- **Gramps fields not yet surfaced:** citations (citations/sources
  detail records), URLs, coordinates, `mediapath`, `<cause>`, and
  `<personref>`; `daterange`/`datespan`/`datestr` date forms (only plain
  dates and `<syear>` years are parsed).

The full Phase 1 design, including the data contracts at each stage
boundary, lives in
[`docs/research/gramps-to-zola-plan.md`](docs/research/gramps-to-zola-plan.md);
Phase 2's parsing, media, display, navigation, search, and styling
decisions are in
[`docs/research/surface-full-gramps-data-plan.md`](docs/research/surface-full-gramps-data-plan.md).
