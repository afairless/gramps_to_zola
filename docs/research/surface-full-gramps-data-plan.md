# Plan: Surface the Full Gramps Dataset — Parser Fidelity, Media, Display, Navigation, Search & Styling

## Status

Research plan for the **Phase 2 bundle** (scope confirmed by the user):

- Fix every parser defect so all data already present in a real `.gramps` file reaches the site.
- Allow absolute media paths (real Gramps exports always use them).
- Display already-parsed-but-hidden fields (event roles, parent/child relationships, full name parts).
- Render images (media pages + person portraits).
- Add family-relationship navigation and a chronological timeline.
- Enable search and add basic styling.
- Regression-net the whole thing with a fixture modeled on the user's real file.

Verified against the tool's current output on `/home/tr/Documents/gramps_examples/data.gramps`:
the site builds, but person titles and the People index render blank (`- [ (I0002)]`),
all 4 place names are empty, note types are empty, events sort by Gramps ID instead of
chronologically, and `static/media/` is empty (absolute paths rejected).

---

## Root Cause Analysis

### Symptom 1 — Most *textual* data never survives parsing

Two encodings exist in Gramps XML for the same field: **attribute** and **child-text
element**. `tests/fixtures/minimal.gramps` (the fixture the parser was written
against) uses the text/attribute-as-element form almost everywhere; the real
`data.gramps` uses the actual Gramps writer's attribute form. The parser implements
exactly one of each pair.

| Data field | `minimal.gramps` (parser supports) | `data.gramps` (parser drops) | Location of drop |
| --- | --- | --- | --- |
| Person display name | `display="Harry Meowser"` / `sort=` attr | `<first>Harry</first> <surname>Meowser</surname>` with no display attr | `NameBuilder::from_start` reads only `display`/`sort`; no fallback to first+surname. `build()` never constructs one. |
| Name type ("Birth Name") | *(not in fixture)* | `type="Birth Name"` on `<name>` | `NameBuilder::from_start` never reads `type` → `Name.name_type` stays `None`, so `Properties → Names` renders `"Name: "` |
| Place name | `<pname><value>Whiskerton</value></pname>` (text path) | `<pname value="England"/>` (attr only) | `"pname"` arm of `handle_start` initializes `place_name = None`; `"value" if st.in_pname` sets a *text* target — an attribute is never read. Place names render empty. |
| Place type | `<ptype>City</ptype>` (text path) | `type="Country"` on `<placeobj>` | `PlaceBuilder::from_start` never reads `type` attr; `<ptype>` is only a text target. |
| Note type | `<notetype>General</notetype>` (text path) | `type="Person Note"` on `<note>` | `NoteBuilder::from_start` reads `handle`/`id` only; `<notetype>` is only a text target. Note pages show an empty Properties table. |
| Event year | `<dateyear><syear>1867</syear></dateyear>` (explicit no-op!) | `val="2000-03-03"` (attr) | `DateVal.year` is hard-coded to `None` in `handle_end("dateval")`; `dateyear`, `syear`, `datemonth`, `dateday` are listed as explicit no-ops. The Events index therefore falls back to Gramps-ID sorting. Accuracy note: `minimal.gramps` actually uses *both* forms (`<dateval val="1867-03-15"…><dateyear><syear>1867</syear></dateyear></dateval>`), so the year loss already affects the existing fixture — the Step 4 fix must cover both encodings. |

### Symptom 2 — Place-name loss cascades into person pages

`event_when_where()` in `src/generator/person.rs` joins date and place name; an empty
place name produces `Birth = "2000-03-03, "` (trailing comma). Fixing the `<pname>`
attribute read (Symptom 1) fixes the cascade with no person-generator change.

### Symptom 3 — Media never reaches the site

`copy_one_media()` in `src/zola_init.rs` rejects any absolute path "for path
traversal". Real Gramps exports record media as absolute POSIX paths
(`src="/home/tr/sources/red_cat.png"`), so every media object is skipped with a
warning. The site has zero images even though all three fixture files exist.

### Symptom 4 — Parsed data exists in the model but is never displayed

These fields are already populated by the parser (verified in the `data.gramps`
dump) yet appear nowhere on the site:

| Field | Model location | Where it should surface |
| --- | --- | --- |
| `EventRef.role` ("Primary") | `Person.event_refs[].role`, `Family.event_refs[].role` | Person/family event lists ("role" chip next to each event) |
| `ChildRef.father_rel` / `mother_rel` ("Birth" etc.) | `Family.child_refs[].father_rel/.mother_rel` | Family page children list |
| `Name.call_name` (nickname), `.suffix`, `.title` | `Person.names[].*` | Person "Names" property |
| Media `change` timestamps | *(not parsed into the model)* | Optional "Last modified" property (Phase-later; not required for this plan) |

---

## Comprehensive XML Element Audit (data.gramps vs parser)

| Element | In data.gramps? | Handled today? | Status |
| --- | --- | --- | --- |
| `childof` / `parentin` / `childref` / `father` / `mother` / `eventref` / `noteref` / `objref` / `place` / `rel` | ✅ | ✅ | — |
| `person` / `family` / `event` / `placeobj` / `object` / `note` / container wrappers | ✅ | ✅ | — |
| `gender` / `first` / `surname` / `type` (event) / `dateval` / `pname` (text form) | ✅ | ✅ | — |
| `name` — `type` attribute | ✅ | ❌ dropped | Fix: capture `name_type` |
| `name` — display fallback | ✅ (many people have no display attr) | ❌ blank title | Fix: first+surname fallback |
| `pname` — `value` attribute | ✅ | ❌ dropped | Fix: read attr |
| `placeobj` — `type` attribute | ✅ | ❌ dropped | Fix: read attr |
| `note` — `type` attribute | ✅ | ❌ dropped | Fix: read attr |
| `dateval` — year extraction (`val` attr + `syear` child) | ✅ | ❌ `year=None` | Fix: parse |
| Media `src` (absolute path) | ✅ all 3 | ❌ skipped | Fix: allow readable absolute paths |

---

## Design Decisions

| Decision | Choice | Rationale (user-confirmed) |
| --- | --- | --- |
| Scope | **Full Phase 2 bundle** — parser defects + media + hidden fields + images + family navigation + timeline + search + styling | Get the entire real dataset on the site, then the site becomes a useful genealogy site, not just a page skeleton |
| Media path policy | **Allow readable absolute paths by default** | Real Gramps files always use absolute `src` paths; rejecting them silently empties the site. The traversal guard still rejects `..` and keeps relative paths sandboxed. Note this is the tool author's explicit security-model relaxation for the local-files use case (no network). |
| Person display name | **Birth Name preferred** — a name with `type == "Birth Name"` drives title / index / sort; otherwise the first name in XML. All names listed in Properties with type labels. | Matches genealogy convention: the name a person was born with is their canonical identity; married/other names remain visible in Properties. |
| Date year parsing | **chrono parser with numeric fallback** | chrono is already a dependency; its strict parsers validate *full* date strings only — chrono 0.4 has no lax `DateTime::parse`, and `Parsed::to_naive_date` rejects anything short of year+month+day (verified against 0.4.45 source), so partial dates always fall through to the scan (see Step 4 for the exact API). Free-text (`about 1800`) and partial (`2000-03`) dates fall back to a leading-4-digit scan; unparseable → `None` (sorts last). Raw date string is always what's displayed. |

> **Stage-boundary note (data-pipeline-architecture):** computing `year` is a
> *derivation*, not a validation — under the three-stage model it belongs in the
> transformation stage, yet Step 4 computes it inside the parser (ingestion). The
> contract that keeps this acceptable: `DateVal.raw` is the single source of truth
> (ingestion stores it unchanged), and `year` is a *documented derived cache*
> (`None` when underivable) consumed only by output-stage sorting/timeline. Keep
> the derivation pinned to `parse_year` with tests so it never drifts from the raw
> string; a later refactor may move it into a `DateVal::year()` accessor without
> changing any output.
| Person-priority vs page-type uniformity | Keep one template per type (no new content "sections" beyond `timeline`), compute richer `[extra]` structures in the generators | Minimal disruption to the existing architecture; Tera stays logic-light |
| Styling | Plain `static/style.css` linked from a shared `base.html`; `compile_sass` stays `false` | No sass dependency; matches current `zola.toml` |
| Search | Zola's built-in search index (`build_search_index = true`) + a `search.html` template with the standard index-[fetching JS] | Zero new dependencies; Zola generates `search-index.json` at build time |

---

## Implementation Steps

Each step is one conventional commit, one testable unit. Follow the
**incremental-development** workflow: implement → test → verify → commit, and never
start step N+1 with failing tests.

---

### Step 1 — `fix(parser): fall back to joined first+surname for display names and parse name type attribute`

**Files:** `src/parser.rs`

- `NameBuilder::from_start`:
  - Read the `type` attribute into `name_type` (currently never read).
  - Keep reading `display`, falling back to `sort`, as today.
- `NameBuilder::build`:
  - When `display_name` is still empty and first and/or surname are present, construct
    `"First Surname"` (join with a space, trimming empties).

**Tests** (`src/parser.rs`, inline-XML style used by the `<rel>` tests):

| Test | Verifies |
| --- | --- |
| `name_without_display_attr_falls_back_to_first_surname` | `<name type="Birth Name"><first>Harry</first><surname>Meowser</surname></name>` → `display_name == "Harry Meowser"` |
| `name_type_attribute_is_parsed` | Same XML → `name_type == Some("Birth Name")` |
| `name_with_display_attr_prefers_attr` | `display="H. M."` → `display_name == "H. M."` (fixture behavior unchanged) |

**Verify:** `cargo test`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo fmt --check`.

---

### Step 2 — `fix(parser): read pname value attribute and placeobj type attribute`

**Files:** `src/parser.rs`

- `handle_start("pname")` arm: initialize `st.place_name = get_attr(e, b"value")`
  (attribute form `<pname value="England"/>`). The existing text path
  (`<pname><value>text</value></pname>`) still overwrites with non-empty text, so the
  fixture keeps working.
- `PlaceBuilder::from_start`: read the `type` attribute into `place_type` when present.
- `handle_text(TextTarget::PlaceType)`: only fill `place_type` when it's still `None`
  (attribute wins; `<ptype>` text covers files that lack the attribute).

**Tests** (`src/parser.rs`):

| Test | Verifies |
| --- | --- |
| `pname_value_attribute_is_parsed` | `<pname value="England"/>` → `Place.name == "England"` |
| `placeobj_type_attribute_is_parsed` | `<placeobj type="Country">` → `place_type == Some("Country")` |
| `ptype_text_still_fills_when_no_attribute` | `<placeobj><ptype>City</ptype></placeobj>` → `place_type == Some("City")` |

Update `src/generator/place.rs` tests to assert the `Name`/`Place type` properties
render from these inputs.

---

### Step 3 — `fix(parser): read note type attribute`

**Files:** `src/parser.rs`

- `NoteBuilder::from_start`: read the `type` attribute into `note_type` when present.
- `handle_text(TextTarget::NoteType)`: only fill when `note_type` is still empty
  (attribute wins; `<notetype>` text covers the fixture).

**Tests** (`src/parser.rs`):

| Test | Verifies |
| --- | --- |
| `note_type_attribute_is_parsed` | `<note type="Person Note">` → `note_type == "Person Note"` |
| `notetype_text_fills_when_no_attribute` | `<notetype>General</notetype>` → `note_type == "General"` |
| `note_with_neither_has_empty_type` | → `note_type == ""`, no warning |

---

### Step 4 — `feat(parser): parse event years with chrono and syear fallback`

**Files:** `src/parser.rs`

- `ParseState` gains `syear_raw: Option<String>` (reset on `dateval` end).
- Move `"syear"` *out* of the no-op arm
  (`"header" | "researcher" | "created" | "styling" | "dateyear" | "syear" | ...`)
  and set `st.text_target = Some(TextTarget::SYear)`; add the `TextTarget::SYear`
  arm in `handle_text` storing into `syear_raw`. `"dateyear"` stays a no-op (container).
- New pure helper `parse_year(s: &str) -> Option<i32>`:
  1. Try `chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d")` → year on success.
     (chrono 0.4.45 has **no** lax `DateTime::parse`; `parse_from_rfc3339` requires a
     full timestamp and `Parsed::to_naive_date` returns `NOT_ENOUGH` for anything
     short of year+month+day — so `"2000-03"` via `"%Y-%m"` would silently fail and
     must go through the digit scan below. The chrono branch is effectively a
     full-ISO *validation* path; the scan already covers every shape in scope.)
  2. Else scan for the first run of 4+ ASCII digits → parse as `i32`.
  3. Else `None`.
- `handle_end("dateval")`: `year = parse_year(st.date_raw).or_else(|| parse_year(st.syear_raw))`;
  reset `syear_raw`.
- **Display edge (`syear`-only files):** with no `val` attribute, `date.raw` is `""`
  and `event_extra` *drops the Date property entirely* (it only renders non-empty raw).
  When the year survived via the `syear` fallback, display it — render the year (e.g.
  `format!("{year}")`) as the Date when `raw` is empty — plus a test asserting the
  Date property appears for an `syear`-only event.

**Tests** (`src/parser.rs`):

| Test | Input `val` | Expected `year` |
| --- | --- | --- |
| `dateval_full_iso_parses_year` | `"2000-03-03"` | `Some(2000)` |
| `dateval_partial_date_parses_year` | `"2000-03"` | `Some(2000)` |
| `dateval_free_text_parses_leading_year` | `"about 1800"` | `Some(1800)` |
| `dateval_syear_fallback` | `val=""`, `<syear>1867</syear>` | `Some(1867)` |
| `dateval_no_year_is_none` | `"unknown"` / missing | `None` |
| `parse_year_invariant` (property-based, `proptest`) | for `year` in 1000..=2999: `format!("{year}")` and `format!("{year}-06-15")` both → `Some(year)`; `""` and `"unknown"` → `None` | the digit-scan invariant holds across shapes |

Update `src/generator/event.rs` tests to assert event index ordering by year.

---

### Step 5 — `fix(media): copy readable absolute media paths by default`

**Files:** `src/zola_init.rs`

- In `copy_one_media`, branch on `rel.is_absolute()` **before** the traversal skips:
  1. `fs::canonicalize(&rel)`; failure (missing file) → warn + skip (unchanged spirit).
  2. If it resolves to a directory → warn + skip.
  3. **Self-copy hazard guard:** if the canonical path equals (or lies under)
     `target_dir`, skip (absolute `src` pointing into the site's own media dir).
  4. Otherwise copy `canonical → target_dir/basename`.
- Relative paths keep the *entire* existing behavior (sandbox to source dir, `..`
  rejection). Update the doc comment explaining the asymmetry: relative paths are
  project-relative and stay sandboxed; absolute paths are an explicit,
  user-declared location outside the source tree.
- Update `media_db` unit-test fixture to add an existing absolute file (expected to
  be copied now) and keep a nonexistent absolute path (expected skip).

**Tests** (`src/zola_init.rs`):

| Test | Verifies |
| --- | --- |
| `copy_media_copies_absolute_existing_file` | `/absolute/photo.jpg` (created in temp) lands in `static/media/` |
| `copy_media_skips_nonexistent_absolute_path` | `/etc/definitely-not-here.png` → skipped with warning |
| `copy_media_still_skips_parent_dir_relative` | `../escape.txt` still rejected |
| `copy_media_skips_path_inside_output` | `src` resolving to `static/media` itself → skipped |

Update README "Behavior notes → Media files" bullet (absolute paths are now copied).

---

### Step 6 — `feat(generator): prefer Birth Name for person titles/sort and label all names`

**Files:** `src/generator/person.rs`

- New helper `preferred_name(person) -> Option<&Name>`: the first name whose
  `name_type == Some("Birth Name")`, else `names.first()`.
- `display_name()` and `sort_key()` use `preferred_name` (display fallback to
  gramps_id unchanged).
- **Shared home for name helpers:** `display_name`/`sort_key` are private to
  `person.rs` today, but Steps 10–11 (family-section labels, timeline people labels)
  call `preferred_name` from other modules. Move all three into a shared module
  (new `src/generator/name.rs`, or `generator/mod.rs`) in this step, so later steps
  import one source of truth instead of re-deriving names.
- `names_display()` renders **every** name with its full parts and type label, e.g.
  `"Birth Name: Harry (Hazza) Meowser Jr."`, `"Married Name: Harry Furball"` —
  surfacing `call_name`, `suffix`, `title` (hidden fields, Symptom 4).

**Tests** (`src/generator/person.rs`): extend `sample_db` with a person carrying two
names (Birth Name + Married Name):

| Test | Verifies |
| --- | --- |
| `person_page_prefers_birth_name_for_title_and_index` | title is the Birth Name; index line uses it |
| `person_page_lists_all_names_with_types_and_extras` | `Properties → Names` contains both labels, call name, suffix |
| `person_without_birth_name_uses_first_name` | no `type="Birth Name"` → `names[0]` unchanged |

---

### Step 7 — `feat(generator): list all life events with roles on person pages`

**Files:** `src/generator/person.rs`, `src/templates.rs` (`person.html`)

- `person_extra` gains `extra.events` — for **each** resolved `event_ref`:
  `{ type, date, place, role, url }` (role defaulting to `"Primary"`-style raw string
  when absent; url from the existing slug scheme). The first-Birth/first-Death
  summary properties are kept untouched.
- `person.html` renders the events list under a "Life events" heading, each row
  showing `type — date, place` with an inline role label.

**Tests** (`src/generator/person.rs`):

| Test | Verifies |
| --- | --- |
| `person_page_lists_all_events_with_roles` | two eventrefs → two entries with equal dates, places, `url`s; roles match the fixture |
| `person_without_events_omits_events_key` | empty `event_refs` → no `extra.events` |

---

### Step 8 — `feat(generator): show child relationship types on family pages`

**Files:** `src/generator/family.rs`, `src/templates.rs` (`family.html`)

- Replace the flat `Children = "I0000, I0001"` property with `extra.children`, one
  entry per child: `{ id, label, rel, url }` where `rel` renders `father_rel` /
  `mother_rel` (both present *and equal* → render the single label once, e.g.
  `"Adopted"` for an adopted/adopted child; differing → `"father: X, mother: Y"`;
  missing → `""` → omit rel from the row). `Father`/`Mother` properties stay.
- `family.html` renders children with their relationship text instead of a bare ID
  string.

**Tests** (`src/generator/family.rs`): update `family_page_has_expected_frontmatter`
and add:

| Test | Verifies |
| --- | --- |
| `family_page_lists_children_with_relations` | `extra.children[0].rel == "Birth"` |
| `family_children_with_differing_relations_join_both` | `fatherrel="Birth"`, `motherrel="Adopted"` → combined text |

---

### Step 9 — `feat(templates): render images on media pages and portraits on persons`

**Files:** `src/generator/media.rs`, `src/generator/person.rs`, `src/templates.rs`

- **Prerequisite wiring (blocking):** the generators cannot answer "will this media
  be copied?" today — `Generator` only carries `{db, idx, output_dir}`, media
  copying runs *after* generation in `main.rs`, and relative media paths resolve
  against the `.gramps` file's directory, which the generator never sees. Extract
  the resolution/copyability decision from `copy_one_media` into a shared helper,
  e.g. `zola_init::media_copy_target(media, source_file, output_dir) ->
  Option<PathBuf>` (returns the target basename for paths copied under the Step 5
  rules; `None` for skipped), and feed its output into generation — pass
  `source_file` to `Generator` (`mod.rs`/`main.rs` wiring) or precompute a
  handle → copied-basename map — so `media_extra` and `person_extra` consult one
  source of truth.
- `media_extra`: when `mime` starts with `image/` **and** `media_copy_target` says
  the file will be copied, add `extra.image = "/media/<basename>"`. When `mime` is
  absent entirely, set no image URL (link-only behavior unchanged).
- `media.html`: render `<img src="{{ page.extra.image }}" alt="{{ description }}">`;
  non-images keep the existing link-only behavior.
- `person_extra`: `extra.portrait` = URL of the first `media_ref` that resolves to an
  image, resolved via `g.idx.by_handle`, computed on the *parsed* mime: only
  `image/*` mimes qualify. There is no "file exists → try it as an image" fallback —
  the copy decision is the helper's job, and a non-image mime that happens to exist
  must never render as an image.
- `person.html`: portrait `<img>` above the title when present.

**Tests:**

| Test | Verifies |
| --- | --- |
| `media_page_sets_image_url_for_image_mime` (media.rs) | `extra.image == "/media/red_cat.png"` |
| `media_page_omits_image_url_for_non_image` | PDF mime → no `extra.image` |
| `person_page_sets_portrait_from_first_image_media` (person.rs) | `extra.portrait` matches the referenced media URL |
| template smoke tests | `person.html` / `media.html` still parse (existing `tera` smoke) |

---

### Step 10 — `feat(generator): add family relationships to person pages`

**Files:** `src/generator/person.rs`, `src/templates.rs` (`person.html`)

- `person_extra` gains `extra.family`, computed from the person's families via
  `g.idx.by_handle` (all handles deduped by gramps ID):
  - `parents` — father/mother of every `child_of` family.
  - `siblings` — other children (excluding self) across all `child_of` families.
  - `partners` — the *other* parent in every `parent_in` family (mother when self is
    the father, father when self is the mother).
  - `children` — every `child_ref` of every `parent_in` family (deduped).
- Each entry `{ id, label, url }` (label = preferred display name). Categories with
  no entries are omitted.
- `person.html` renders "Parents", "Siblings", "Partner(s)", "Children" subsections
  under a "Family" heading.

**Tests** (`src/generator/person.rs`): extend `sample_db` to a three-generation
shape (grandparent family, parent family with two children):

| Test | Verifies |
| --- | --- |
| `person_page_parents_from_child_of` | both parents listed, in father→mother order |
| `person_page_siblings_exclude_self_and_dedupe` | other child appears once even if in two families |
| `person_page_partners_from_parent_in` | other parent only |
| `person_page_children_from_parent_in` | both children, linked |
| `isolated_person_omits_family` | no child_of/parent_in → no `extra.family` |

---

### Step 11 — `feat(timeline): add chronological site-wide timeline page`

**Files:** `src/generator/timeline.rs` (new), `src/generator/mod.rs`,
`src/generator/home.rs`, `src/index.rs` (read-only use)

- New generator module `timeline::generate`: writes `content/timeline/_index.md`
  (`template = "section.html"`, title `"Timeline"`). One bullet per event sorted by
  `(DateVal.year ?? inf, gramps_id)`: `**<raw date>** EventType — Place`, followed
  by linked participating people with roles (`reverse_links(event_ref)` filtered to
  `ObjectType::Person`, deduped). The date shown is the *raw* string — see the Date
  year parsing decision: only `year` is derivable, `MM-DD` is not, so "YYYY-MM-DD"
  would mislead for partial/free-text dates.
- **Person labels:** `reverse_links` entries carry bare gramps-ID labels by design;
  the timeline must resolve each `ObjectRef` to its person and render the shared
  `preferred_name` helper (Step 6), not the raw link label.
- `home::generate` adds a `Timeline` link line to the home body.
- Register `generate_timeline()` on `Generator` in `mod.rs`; call it from `main.rs`.

**Tests** (`src/generator/timeline.rs` unit + integration):

| Test | Verifies |
| --- | --- |
| `timeline_orders_events_chronologically` | death (2020) sorts after births (1938–2000) |
| `timeline_lists_people_per_event_with_roles` | event bullet names the referenced person |
| `timeline_handles_empty_and_undated` | empty db → page exists with no bullets; undated events sort last |
| `home_page_links_timeline` (home.rs) | body contains `- [Timeline](/timeline/)` |

---

### Step 12 — `feat(search): enable search index and add search page`

**Files:** `src/zola_init.rs`, `src/generator/search.rs` (new), `src/generator/mod.rs`,
`src/main.rs`, `src/templates.rs`

- `render_config`: `build_search_index = true` (Zola then emits `search-index.json`
  on build).
- New `search::generate`: writes `content/search.md` (`template = "search.html"`,
  title `"Search"`, empty body, `searchable = false` so the search page never
  matches itself and pollutes its own results).
- New `search.html` template: a text input + the standard Zola search JS
  (`fetch('/search-index.json')`, filter by `title`/`content`, render result links).
- Wire into `Generator`/`main.rs` alongside the other generators.

**Tests:** `zola_init` config test asserts `build_search_index == true`; template
smoke test parses `search.html`; an integration test asserts `content/search.md`
exists with `template = "search.html"`.

---

### Step 13 — `feat(templates): extract shared base layout and add basic stylesheet`

**Files:** `src/templates.rs`, `src/zola_init.rs`

- New `base.html`: `<head>` (title, `<link rel="stylesheet" href="/style.css">`),
  a nav bar (`Home · People · Families · Events · Places · Sources · Media ·
  Repositories · Notes · Timeline · Search`), `{% block content %}`, footer with
  `{{ config.extra.generator.tool }}` provenance.
- All 11 item/section/home templates (`index`, `section`, 8 type pages, `search`)
  become `{% extends "base.html" %}` around their `<main>` content.
- `zola_init::scaffold` writes `static/style.css` (plain CSS: layout, page width,
  nav, properties `<dl>`, link lists; no sass).

**Notes:** Tera (Zola's template engine) supports `{% extends %}`/`{% block %}`.
`base.html` must be in the `TEMPLATES` registry *and* written to `templates/` by
`scaffold` — otherwise `{% extends "base.html" %}` fails at `zola build`. The
existing template smoke test hard-asserts `TEMPLATES.len() == 10`
(`src/templates.rs`) and must be updated to 12 (11 page templates + `base.html`).
Add a real `zola build` smoke assertion in the integration tests, gated on the
`zola_available()` skip pattern (integration tests never invoke the `zola` binary
today; without the gate `cargo test` fails on machines without zola).

---

### Step 14 — `test: add realistic fixture and end-to-end assertions`

**Files:** `tests/fixtures/realistic.gramps` (new), `tests/fixtures/photos/` (reuse),
`tests/integration.rs`

The fixture is a trimmed, self-contained mirror of `data.gramps`'s *encoding*:

- People with `type="Birth Name"` names and **no** `display`/`sort` attributes;
  one person with a second (`Married Name`) name incl. a nickname.
- `<pname value="..."/>`, `<placeobj type="..."/>`, `<note type="Person Note"/>`,
  `<rel type="Unknown"/>`.
- **Child relationship types:** at least one `childref` carrying
  `fatherrel="Birth"` / `motherrel="Adopted"` (or similar) — `data.gramps` has no
  `fatherrel`/`motherrel` at all, so Step 8's `extra.children[].rel` rendering is
  otherwise unit-test-only.
- Events mixing full ISO, partial (`2000-03`), and free-text (`about 1999`) dates.
- One media object with a relative path to `tests/fixtures/photos/harry_meowser.jpg`
  (fixture-safe copy), plus one absolute path for the absolute-copy path.
- **Hermetic absolute path:** a checked-in XML file cannot point at a runtime temp
  file. Materialize the fixture during the test in a `tempfile` directory — copy the
  checked-in bytes and substitute a placeholder (e.g. `@ABS_MEDIA@` → the temp
  file's absolute path), or build the XML string in code — so the absolute-copy
  assertion is deterministic.

Integration assertions: person page title/`Names` property/index line; place name +
type; note type; events index chronological; `extra.events` roles; `extra.family`
relationships; `extra.children` rel text; portrait + media image URLs; timeline
page; `build_search_index`; the media file actually copied in a temp output dir;
`zola build` succeeds on the generated site — guarded by the existing
`zola_available()` skip pattern as in the scaffold tests.

---

### Step 15 — `docs: update README for media behavior and new features`

**Files:** `README.md`

- Behavior notes: absolute media paths are now copied (traversal guard still
  applies to relative `..`); images rendered on media/person pages.
- **Security section rewrite:** the current README text says "absolute paths and
  `..` segments are rejected" — no longer true after Step 5. State the trust model:
  absolute `src` values are *trusted local paths* (the `.gramps` file declares which
  local files a generated site may publish), so the tool should not be run on
  untrusted `.gramps` input; relative paths stay sandboxed and the `..` rejection
  and self-copy hazard guard (Step 5) remain.
- "What gets generated": `timeline/`, `search.md`, `search.html`, `base.html`,
  `static/style.css`.
- Feature list under "Limitations and future phases": search/pictures/timeline moved
  to "done"; remaining deferrals (thumbnailing, incremental regen, external themes,
  maps, citations/urls/attributes/coords, `daterange`/`datespan`/`datestr`,
  `mediapath`, `<cause>`, `<personref>`).

---

## Ordering Rationale

1. **Steps 1–4 (parser fidelity) first** — every later step renders *something* of
   a person/place/event, so the underlying data must be correct first. Each step is
   independently testable with inline-XML tests; none blocks another.
2. **Step 5 (media) before Step 9 (images)** — portraits and `<img>` tags are only
   meaningful once files actually reach `static/media/`.
3. **Steps 6–9 (display) build on the parser** — Birth-Name preference (6) depends
   on the `type` attr fix (1); event lists (7) and children relations (8) surface
   fields parsed long ago; images (9) is the only template change so far.
4. **Steps 10–11 (navigation/timeline) after display** — they reuse the display-name
   helper and the reverse-link index, and Step 11 needs Step 4's years.
5. **Steps 12–13 (search/styling) last** — Step 13 refactors *every* template; doing
   it before Steps 7–11 would create merge churn. Step 12's nav link lands in the
   base layout introduced in Step 13.
6. **Steps 14–15 (fixture + README) final** — the fixture asserts the whole surface;
   adding it earlier would pin down frontmatter shapes that Steps 6–12 change.

## Edge Cases Considered

| Edge case | Behavior |
| --- | --- |
| `display`/`sort` attr present *and* first+surname present | attribute wins (unchanged for the existing fixture) |
| Person with zero names | display falls back to gramps_id (unchanged) |
| Name with only first or only surname | join whatever exists, trim to non-empty |
| `<pname>` with both attr and text | text wins when non-empty (text is semantically richer) |
| Place/note with neither attr nor text type | stays `None`/`""`, no warning |
| Free-text year (`about 1800`) | leading-4-digit scan → 1800 |
| Missing/empty year | `None` → sorts last, raw string displayed |
| Absolute media path that doesn't exist | warn + skip (does not halt generation) |
| Absolute media path resolving inside the site's own `media/` dir | skip (self-copy hazard) |
| Two media objects with the same basename | existing last-wins warning; unchanged |
| Person in two families | siblings/children deduped by gramps ID |
| Self-referencing child in a family | excluded from siblings |
| Empty database | all generators emit valid empty pages; home/timeline render with no bullets |
| `<dateval>` outside an event / `<syear>` outside a dateval | guarded by existing `in_dateval`/`current_event` state; no panic |

## Out of Scope (explicit deferrals, unchanged from today)

`attribute*`, URLs, citations (`citationref`/`source` detail records), coordinates
(`coord`), tags (`tagref`), LDS ordinances (`lds_ord`), `daterange`/`datespan`/
`datestr`, `mediapath`, `<cause>`, `<personref>`, media thumbnailing, incremental
regeneration, streaming parse, external Zola themes, map rendering, and PDF/video
embedding (non-image media stays a link).

## Verification Checklist

```bash
cd /home/tr/Documents/gramps_to_zola

# After every step:
cargo test
cargo clippy --all-targets --all-features -- -D warnings
cargo fmt --check

# After every step touching generation (end-to-end sanity):
cargo run --release /home/tr/Documents/gramps_examples/data.gramps /tmp/phase2-site
cd /tmp/phase2-site && zola build && grep -c 'Harry Meowser' public/people/index.html

# Final manual review of the real dataset:
cd /tmp/phase2-site && zola serve   # then check:
# - People index shows real names (no blank entries)
# - Person pages: portrait images, Birth/Death + all life events with roles, Family section
# - Places show names + types; events sort chronologically
# - Timeline page ordered 1938 → 2020
# - Media pages render <img>; /media/*.png 200
# - Search box returns results for "Meowser"
```
