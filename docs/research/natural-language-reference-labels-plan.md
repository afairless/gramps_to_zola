# Plan: Natural-Language Labels for Every Gramps Object Reference

## Status

Research plan for **Phase 3: reference-label elaboration** — every cross-reference
to a Gramps object on the generated site shows the Gramps ID *and* a human-language
description, so a viewer can tell what is being referred to without clicking through.

Scope and format decisions were confirmed by the user on 2026-09-10:

| Decision | Choice |
| --- | --- |
| Scope | **Every reference site-wide** — `[extra.links]` / `[extra.referenced_by]` on all 8 item-page types, all 8 section indexes, the family page's Father/Mother properties, and the event, note, and family page titles (removing the h1 double-ID wart) |
| Event label, multiple participants | **Primary-role people only**, falling back to all participants when nobody is Primary; append `& N other(s)` when non-Primary people exist alongside Primary ones |
| Note preview length | **~12 words**, whitespace-collapsed, ellipsis (`…`) only when truncated; empty notes fall back to the bare ID |
| Family label | **Both parents joined with ` & `** (`Tom Meowser & Jane Meowser`), falling back to one parent, then first child, then bare ID |
| Note / family page titles (h1 wart) | Note: **type + preview** (`General: This is a biographical note…`); family: both-parents description; a template guard drops the redundant `(ID)` chip when the title is a bare ID |

The site's current output was inspected (`.phase2-site/`, generated from
`tests/fixtures/minimal.gramps`): people, places, sources and repositories already
render "description (ID)"; events, notes, families, media fallbacks, the
Links/Referenced-by sections, and the family Father/Mother properties do not.

**Post-review amendments (2026-09-10):** (1) The **event page title** — currently
the one-word type ("Birth") — will include a participant name, mirroring the
timeline's rendering ("Birth of Harry Meowser"). (2) The **lower-on-the-page Links
/ Referenced-by sections** (on an event page: Links → Places and Notes, Referenced
by → People — all bare IDs) are explicitly in scope; Step 2 fixes them site-wide
via `links_table`, the one helper every item page uses. (3) The **h1 double-ID
wart** — note pages render `N0000 (N0000)` and family pages `F0000 (F0000)` because
their titles are the bare Gramps ID — is fixed: notes take `"{type}: {preview}"`
(user decision), families take the both-parents description (Steps 4–5), and a
template guard drops the redundant `(ID)` chip whenever the title equals the ID
(Step 6; also covers unnamed-person pages).

---

## Investigation: where bare-ID (or unhelpful) references appear

The root cause is one function: `links_table()` in `src/generator/mod.rs` builds
every link entry as `{ id, label, url }` with `label = gramps_id` — for **all 8
object types**, in both the outgoing (`links`) and incoming (`referenced_by`)
sections of every item page. The section indexes are generated per-type and are
individually deficient. Full inventory:

| # | Location | Current rendering | Verdict |
| --- | --- | --- | --- |
| 1 | **`links_table` (Links / Referenced-by — the lower-on-the-page sections on every item page)** | `label = "E0000"`, `"P0000"`, `"I0000"`, `"N0000"`, … — bare ID for all 8 types (e.g. an event page's Links → Places shows `P0000`, Referenced by → People shows `I0000`) | ❌ Fix site-wide |
| 2 | **Event page title** (h1, breadcrumb, `<title>`, search index) | `Birth`, `Death` — one-word type, no person, though the timeline already names a participant | ❌ Fix (user-requested) |
| 3 | **Note page title** (h1, breadcrumb, `<title>`, search index) | `N0000` — title is the bare ID, so the h1 renders `N0000 (N0000)` (ID + redundant chip) | ❌ Fix (user-requested) |
| 4 | **Family page title** (h1, breadcrumb, `<title>`, search index) | `F0000` — same double-ID h1 (`F0000 (F0000)`) | ❌ Fix (user-requested) |
| 5 | **Events section index** (`content/events/_index.md`) | `- [Birth (E0000)]` — one-word type only, no person | ❌ Fix (user-reported) |
| 6 | **Notes section index** (`content/notes/_index.md`) | `- [N0000]` — bare ID | ❌ Fix (user-reported) |
| 7 | **Family page Father/Mother properties** | `Father = I0002`, `Mother = I0001` — bare IDs | ❌ Fix |
| 8 | **Families section index** | `- [Tom Meowser (F0000)]` — first named parent only; the other spouse is invisible | ❌ Fix |
| 9 | **Media index + media links with no description** | `- [M0001]` (media.rs falls back to the bare ID) | ❌ Fix (show the file name) |
| 10 | People index | `- [Harry Meowser (I0000)]` (named people only — an unnamed person renders `I0005 (I0005)`; dedupe added in Step 2) | ◐ Model to follow + dedupe |
| 11 | Places / Sources / Repositories indexes | `- [Whiskerton (P0000)]`, `- [Meowser Family Bible (S0000)]`, `- [Whiskerton Historical Archive (R0000)]` | ✅ Already good |
| 12 | Timeline | `- **1867-03-15** Birth — Whiskerton: Harry Meowser (Primary)` | ✅ Already elaborated — model for the event title |
| 13 | Person life-event rows, family nav (parents/siblings/partners/children), family children rows | names only (rows carry `id` in frontmatter) | ◐ Deferred (see Out of scope) |
| 14 | Home page | counts only | ✅ N/A |

---

## Design

### Label format

Every reference renders as **`<description> (<gramps ID>)`** — the same shape the
people index already uses. When the description is empty **or equals the Gramps ID**
(e.g. a person with no names, whose `display_name()` falls back to the ID), the
bare ID is shown once, never `I0000 (I0000)`. This dedupe applies everywhere a
`(ID)` suffix is appended — link labels, index lines (people, notes, families,
media), the family Father/Mother properties, and page titles alike.

The `{ id, label, url }` frontmatter contract is unchanged — `id` stays the raw
Gramps ID, `label` becomes the elaborated text. No template changes are needed
(templates already render `link.label`); a later styled-ID chip could use `id`
without regeneration.

### Description source per type

| Type | Description |
| --- | --- |
| Person | `display_name()` from `src/generator/name.rs` (preferred name — Birth Name first, else first name, else the person's own ID) |
| Family | Both parents' display names joined `" & "`; else one parent; else first child; else `""` — skipping members whose `display_name()` equals their own Gramps ID (an unnamed member is treated as unknown, not as a description) |
| Event | `"<event type> of <participants>"` — see participant logic below; falls back to the event's optional `<description>` field, then the bare event type (e.g. `Graduation` — review decision 2026-09-10; never `""`) |
| Place | `place.name` |
| Source | `source.title` |
| Media | `description`, else the file name (last path segment), else `""` |
| Repository | `repository.name` |
| Note | First ~12 words of the text (see note preview below), else `""` |

### Event participant logic (user decision: Primary-role people only)

Participants are derived from the reverse-link index — the same data the timeline
already uses — filtered to `ObjectType::Person` (families and other objects are
never participants), deduped by Gramps ID, in the deterministic reverse-link order
(person-vector order; reverse links are built from keys sorted by
`(object_type, index)`, so output stays byte-identical across runs). Each
participant's role is resolved from their own `event_ref` for that event, defaulting
to `"Primary"` (Gramps's default) — exactly the logic of `role_for()` in
`src/generator/timeline.rs`.

Then:

1. If **at least one** participant has role `"Primary"`: label the Primary people
   joined with `" & "`; if non-Primary participants also exist, append
   `" & N other(s)"`.
2. If **no** participant is Primary (e.g. a marriage whose spouses carry the
   `"Family"` role): label **all** participants joined with `" & "`.
3. If there are **no** person participants: use the event's `description` when
   non-empty; else the **bare event type** — the label is `Graduation (E0009)`,
   the title `Graduation`. The event description never falls back to `""`.

Examples (minimal fixture unless noted; review-amended 2026-09-10 — the
`& N other(s)` example is exercised by the realistic fixture, extended in Step 3):

```text
Birth of Harry Meowser (E0000)          — Harry is Primary (minimal)
Death of Harry Meowser (E0001)          — Harry is Primary (minimal)
Marriage of Jane Meowser (E0002)        — Jane is the only person (role Family) → fallback: all participants (minimal)
Birth of Harry Meowser (E0003)          — Harry is the only person participant (realistic)
Marriage of Harry Meowser & 1 other (E0004)  — Harry is Primary, Luna (Witness) also participates (realistic, extended in Step 3)
```

### Event page titles (user-requested)

The event page title — and therefore the h1, the breadcrumb, the `<title>` tag, and
the Zola search-index title — becomes `event_description()` itself: the bare
description with **no** Gramps-ID suffix (`link_label` is `event_description()`
plus `" (E0000)"`; the title is the same text minus that suffix), because the h1
already renders the ID via the `gramps_id` chip:

```text
Birth of Harry Meowser        (was: Birth)
Death of Harry Meowser        (was: Death)
Marriage of Jane Meowser      (was: Marriage)
```

Events with no person participants fall back to the event's `<description>` field,
then the bare type — the same fallback chain as the link label. Side benefit: events
become searchable by participant name in the site search, where today only the
one-word type is indexed. The timeline's participant-with-role rendering (already
elaborated) is the model; event titles reuse the same `event_participants` data.

### Note and family page titles (fixing the h1 double-ID wart)

The "h1 wart" is the page title duplicating the ID chip: note pages set
`title = gramps_id` and family pages do the same, so the h1 renders `N0000 (N0000)`
and `F0000 (F0000)` — the ID appears once as the heading and again in the gray
`(…)` chip that every item template appends. Title changes:

| Page | Title becomes | Fallbacks |
| --- | --- | --- |
| Note | `"<note type>: <preview>"` — `General: This is a biographical note about Harry Meowser.` | type alone → preview alone → bare ID |
| Family | the `"{father} & {mother}"` family description (same text link labels use) | one parent → first named child → bare ID |

The `": "` separator matches the existing "Label: value" pattern on person pages
("Birth Name: Harry Meowser") and child relations ("father: Birth, mother:
Adopted"). Index lines are untouched: the Notes index keeps its preview-only label
(an earlier decision), while the note *page* title adds the type.

A defensive **template guard** also drops the redundant chip whenever a title
equals the Gramps ID — covering the fallback cases (an empty description) and any
unnamed person whose display name is their own ID. Search side effects: note
titles become searchable by both type and content words; family titles by spouse
names. URLs/slugs are unaffected (files stay `<lowercase id>.md`; IDs stay
canonical for URLs).

### Note preview (user decision: ~12 words)

- Collapse all whitespace (newlines, paragraph breaks, runs of spaces) to single
  spaces and trim.
- Take the first 12 whitespace-delimited words.
- Append `…` (U+2026) only when text remains beyond the 12th word; a note of
  ≤ 12 words renders verbatim.
- Empty / whitespace-only notes produce `""` → the reference falls back to the
  bare ID.
- Markdown characters are kept verbatim; only whitespace is normalized. Known
  simplification, with one caveat (review 2026-09-10): section-index lines and
  page titles render these characters as Markdown — the index body is rendered
  Markdown, not plain text — so a preview containing `]`, unbalanced `(`/`)`,
  `*`, or backticks can mangle the generated link or render in-label emphasis.
  Recommended fix: strip a small metacharacter set (`]`, `` ` ``, `*`, `_`, and
  unbalanced brackets/parens) inside `note_preview` — a transformation-stage
  change, not a template change — or explicitly accept the mangling.

### Family label (user decision: both parents)

`family_description()`: father and mother (in that order) resolved as persons;
both named → `"<father> & <mother>"`; one named → that name; none → first named
child; none → `""` (bare ID). A member whose display name equals their own Gramps
ID counts as unnamed and is skipped. Father and mother resolving to the same
person (data error) render once.

### Media description (new fallback)

`media_description()`: `description` when non-empty, else the last path segment of
`media.path` (real exports store absolute paths — the file name is the readable
part), else `""`. This replaces `display_title()`'s bare-ID fallback and the same
fallback is used by `links_table` labels.

---

## Before / after summary

| Spot | Before | After (minimal fixture) |
| --- | --- | --- |
| Event page title | `Birth` | `Birth of Harry Meowser` |
| Note page title | `N0000 (N0000)` h1 | `General: This is a biographical note about Harry Meowser. (N0000)` |
| Family page title | `F0000 (F0000)` h1 | `Tom Meowser & Jane Meowser (F0000)` |
| Events index | `- [Birth (E0000)]` | `- [Birth of Harry Meowser (E0000)]` |
| Notes index | `- [N0000]` | `- [This is a biographical note about Harry Meowser. (N0000)]` |
| Families index | `- [Tom Meowser (F0000)]` | `- [Tom Meowser & Jane Meowser (F0000)]` |
| Person page → Links → Events | `E0000` | `Birth of Harry Meowser (E0000)` |
| Person page → Links → Notes | `N0000` | `This is a biographical note about Harry Meowser. (N0000)` |
| Person page → Links / Referenced-by → Families | `F0000` | `Tom Meowser & Jane Meowser (F0000)` |
| Event page → Links → Places | `P0000` | `Whiskerton (P0000)` |
| Event page → Links → Notes | `N0000` | `This is a biographical note about Harry Meowser. (N0000)` |
| Event page → Referenced by → People | `I0000` | `Harry Meowser (I0000)` |
| Note page → Referenced by → People | `I0000` | `Harry Meowser (I0000)` |
| Media object without description | `M0001` | `scan.pdf (M0001)` |
| Family page → Properties → Father / Mother | `I0002` / `I0001` | `Tom Meowser (I0002)` / `Jane Meowser (I0001)` |

---

## Implementation steps

Follow **incremental-development** per step: implement → `cargo test` →
`cargo clippy --all-targets --all-features -- -D warnings` → `cargo fmt --check` →
commit with a conventional message. Never start step N+1 with failing tests.

### Step 1 — Shared label helpers

**New file `src/generator/label.rs`** (mirrors the shared-helper pattern of
`src/generator/name.rs`):

- `pub(crate) fn note_preview(text: &str, max_words: usize) -> String` —
  whitespace collapse, word boundary cut, `…` when truncated, `""` when empty.
- `pub(crate) fn family_description(db: &GrampsDatabase, idx: &ResolvedIndex, family: &Family) -> String` — the fallback chain above, using `name::display_name`.
- `pub(crate) fn media_description(media: &MediaObject) -> String` — description → file name → `""`.
- `pub(crate) fn event_participants(db: &GrampsDatabase, idx: &ResolvedIndex, event_index: usize) -> Vec<(usize, String)>` — person indices + roles, deduped, deterministic order. Extracted from (and shared with) `timeline.rs`'s `people_with_roles`/`role_for`.
- `pub(crate) fn event_description(db: &GrampsDatabase, idx: &ResolvedIndex, event_index: usize, event: &Event) -> String` — the participant logic; description fallback, else the bare event type.
- `pub(crate) fn object_description(db: &GrampsDatabase, idx: &ResolvedIndex, obj_ref: ObjectRef) -> String` — per-type dispatch.
- `pub(crate) fn link_label(db: &GrampsDatabase, idx: &ResolvedIndex, obj_ref: ObjectRef) -> String` — `"<description> (<id>)"`, bare ID when description is empty or equals the ID.

**Also:** refactor `src/generator/timeline.rs` to consume `event_participants`
(behavior must be identical — existing timeline tests pass unchanged).

**Tests:** unit tests for every helper — truncation boundary (12 words exact vs
13), ellipsis presence/absence, whitespace collapse, empty note; family fallback
chain (both / one / child / none / unnamed-member skip / same-person dedupe);
event participant partitioning (Primary only, all-fallback, Primary + `& N
other(s)`, zero participants → description fallback → bare type); media fallback (description /
file name / neither); `link_label` bare-ID dedupe.

### Step 2 — Links and Referenced-by labels site-wide

**`src/generator/mod.rs`:** change `links_table` to take the index:
`pub fn links_table(db: &GrampsDatabase, idx: &ResolvedIndex, links: &[(ObjectRef, String)]) -> toml::Value` and use `label = link_label(db, idx, obj_ref)`. Update the 16 call sites (2 per generator: `event.rs`, `family.rs`, `media.rs`, `note.rs`, `person.rs`, `place.rs`, `source.rs`, `repository.rs` — all already pass `g.db, g.idx`).

**This is the fix for the lower-on-the-page sections** the reviewer flagged on event
pages — Links → Places (`Whiskerton (P0000)`) and Notes (preview), Referenced by →
People (`Harry Meowser (I0000)`) — and, because every item page shares the helper,
the identical sections on all other pages. No template changes: every template
already renders `link.label`.

**Also (people index line, review 2026-09-10):** `person.rs`'s people-index label
is the one place a `(ID)` suffix is appended outside `links_table` —
`- [{display} ({id})]` — and it does **not** dedupe: an unnamed person (whose
`display_name()` is their own ID) renders `I0005 (I0005)` today. Route that index
label through `link_label` too (`ObjectRef::person(index)`), so an unnamed person
renders `- [I0005]` — honoring the “never `I0000 (I0000)`” rule site-wide.

**Tests:** unit test in `mod.rs` (label composition per type); integration
assertions in `tests/integration.rs` — the `full_pipeline_generates_expected_person_page` links/referenced_by labels change from `"F0000"` to `"Tom Meowser & Jane Meowser (F0000)"`, event labels to `"Birth of Harry Meowser (E0000)"`, note label to the note preview; the event page's `links["places"]` label becomes `"Whiskerton (P0000)"` and `referenced_by["people"]` becomes `"Harry Meowser (I0000)"`; likewise the note-page and event-page assertions in the realistic-fixture test.

### Step 3 — Events: index labels + page titles

**`src/generator/event.rs`:**

- `index_label` becomes `link_label(db, idx, ObjectRef::event(index))` (event type +
  participants, ID appended) → `- [Birth of Harry Meowser (E0000)]`.
- The page title becomes `event_description(db, idx, index, event)` — the same
  description without the ID suffix — so the h1/breadcrumb/`<title>` render
  `Birth of Harry Meowser` alongside the existing `(E0000)` chip (see "Event page
  titles" in Design).

**Fixture extension (review 2026-09-10):** extend `tests/fixtures/realistic.gramps`
so the `& N other(s)` branch is exercised end-to-end — the minimal fixture has no
Witness role and no Primary + non-Primary mix, so this user-confirmed branch is
unit-tested only today. Suggested change (minimal diff, no new objects): on event
`E0004` (Marriage of Harry Meowser and Luna Furball, `_e005`), set Harry's role
`Family` → `Primary` and Luna's role `Family` → `Witness`. Expected effects, which
the affected assertions must be updated to match:

- `E0004` label/title: `Marriage of Harry Meowser & 1 other` — `… (E0004)` for the
  index line and link labels, the bare text as the page title.
- Timeline bullet for `E0004` (integration): `Marriage — England: Harry Meowser (Primary), Luna Furball (Witness)` (was `… (Family), … (Family)`).
- Realistic person-page test: Harry's life-event row role for the marriage
  (`events[1]["role"]`) `"Family"` → `"Primary"`.

**Tests:** `event.rs` unit tests — index lines become `- [Birth of Harry Meowser (E0001)]`, `- [Marriage of Jane Meowser (E0002)]`, etc., and `event_page_has_expected_frontmatter` updates its title assertion from `"Birth"` to `"Birth of Harry Meowser"`; integration:

- minimal events index (in date order): `- [Birth of Harry Meowser (E0000)]`,
  `- [Marriage of Jane Meowser (E0002)]`, `- [Death of Harry Meowser (E0001)]`
  (each `/events/<id>/`)
- realistic events index (7 lines, in date order): `- [Birth of Tom Meowser (E0000)]`,
  `- [Birth of Luna Furball (E0001)]`, `- [Marriage of Tom Meowser & Jane Meowser (E0002)]`,
  `- [Birth of Harry Meowser (E0003)]`, `- [Death of Tom Meowser (E0005)]`,
  `- [Marriage of Harry Meowser & 1 other (E0004)]`, `- [Birth of Kitty Meowser (E0006)]`
  (each `/events/<id>/`)
- realistic `e0003` title assertion `"Birth"` → `"Birth of Harry Meowser"`, plus the
  new `e0004` title assertion → `"Marriage of Harry Meowser & 1 other"`, and the
  knock-on assertion updates listed under “Fixture extension” above.

### Step 4 — Notes: index previews + page titles

**`src/generator/note.rs`:**

- The index body line becomes `- [<note_preview(text, 12)> (<ID>)]` when the
  preview is non-empty, else the bare ID `- [<ID>]` — same dedupe as `link_label`
  (route the line through it), so an empty note never renders `N0000 (N0000)`.
- The page title becomes `"<note type>: <preview>"` — e.g.
  `General: This is a biographical note about Harry Meowser.` — falling back to
the type alone, then the preview alone, then the bare ID. This fixes the
`N0000 (N0000)` h1 (the redundant chip is dropped by Step 6's template guard
when the title ends up a bare ID).

**Tests:** `note.rs` unit tests (≤ 12 words renders verbatim without ellipsis, >
12 words truncates with `…`, empty text falls back to bare ID; title composition:
type + preview, type only, preview only, neither → bare ID) and integration
(minimal + realistic notes index lines; `full_pipeline_generates_note_page_with_body`
title assertion `"N0000"` → `"General: This is a biographical note about Harry Meowser."`).

### Step 5 — Families: index labels, Father/Mother properties, page title

**`src/generator/family.rs`:**

- Index label via `link_label` (which uses `family_description`) →
  `- [Tom Meowser & Jane Meowser (F0000)]`; a family with no named member hits
  `link_label`'s empty-description dedupe → `- [F0002]`, never `- [(F0002)]`.
- Father/Mother properties become `"<Name> (<ID>)"` via the shared
  `name::display_name`, **dropping the `(<ID>)` suffix when the display name equals
  the person's own Gramps ID** — an unnamed parent renders the bare ID, never
  `I0002 (I0002)` (same dedupe rule as `link_label`; the Step 6 h1 guard does not
  cover the properties `dl`). When a handle is dangling, the property stays
  omitted (current behavior — do not emit a bare-ID row).
- Delete the local `person_display_for_handle` (it used `names.first()` instead
  of the preferred name — an inconsistency the shared helper fixes). Note it has a
  third call site: `child_row`'s label. Since family-children rows are otherwise
  out of scope, either switch that row to `name::display_name` too (a behavior
  change for children whose first name in XML order is not their Birth Name) and
  say so in Out of scope, or keep a local copy for child rows.
- `family_display_name` (used for the index label) is replaced by
  `family_description`.
- The page title becomes the family description, else the bare ID — fixing the
  `F0000 (F0000)` h1.

**Tests:** `family.rs` unit tests (both-parents, single-parent, unnamed-member
skip → bare ID, Father/Mother property format) — `family_page_has_expected_frontmatter`
title assertion `"F0001"` → `"Harry Meowser & Jane Meowser"` — and integration
(minimal + realistic families index lines, `properties.Father`/`Mother`).

### Step 6 — H1 chip guard in templates

**`src/templates.rs`:** every item template (person, family, event, place, source,
media, repository, note) renders its `({{ page.extra.gramps_id }})` span only when
the title differs from the ID:

```html
<h1>{{ page.title }}{% if page.title != page.extra.gramps_id %} <span class="gramps-id">({{ page.extra.gramps_id }})</span>{% endif %}</h1>
```

A title that *is* the bare ID — an unnamed person whose display name falls back to
the ID, a note or family with an empty description, any future regression —
renders clean (`I0005`, `N0000`, `F0002`), never `I0005 (I0005)`. Steps 3–6
together give every page a meaningful title and guarantee the chip never
duplicates it.

**Tests:** `templates.rs` — extend the smoke tests to render the chip when
`page.title != extra.gramps_id` and assert its absence when they are equal (new
context variant with `title = "I0000"`, `gramps_id = "I0000"`).

### Step 7 — Media fallback

**`src/generator/media.rs`:** `display_title` falls back to the file name before
the ID (page title, index label); links labels come from Step 2's `link_label`
(which uses `media_description`).

**Tests:** `media.rs` unit tests — `M0000` with `path = "scan.pdf"` and no
description renders `scan.pdf` in the index/title; integration if the fixture
exercises it.

### Step 8 — Docs + full verification

**`README.md`:** update the frontmatter example (labels become elaborated, e.g.
`label = "Birth of Harry Meowser (E0000)"`) and the behavior note about
cross-reference links; note that item pages now carry descriptive titles (event:
`Birth of Harry Meowser`, note: `General: This is a biographical note…`, family:
`Tom Meowser & Jane Meowser`).

**Verification:**

```bash
cargo test
cargo clippy --all-targets --all-features -- -D warnings
cargo fmt --check
# regenerate both fixtures and build with the real zola binary
cargo run --release tests/fixtures/minimal.gramps /tmp/labels-minimal
cd /tmp/labels-minimal && zola build
cargo run --release tests/fixtures/realistic.gramps /tmp/labels-realistic  # (materialized fixture: see tests/integration.rs)
```

Inspect: Events index shows `Birth of Harry Meowser (E0000)`-style lines (the
realistic lines from Step 3 — including `Marriage of Harry Meowser & 1 other
(E0004)`); Notes index shows previews (empty notes `- [N0000]`, never
`N0000 (N0000)`); no bare `E…`/`N…`/`I…` labels remain in any `content/*/*.md`
frontmatter `label` field (`grep 'label = "E' content/ -r` style checks); h1s read
`Birth of Harry Meowser (E0000)`, `General: This is a biographical note about Harry
Meowser. (N0000)`, `Tom Meowser & Jane Meowser (F0000)` and no page **or index
line** doubles its ID (`grep -rnE '\([A-Z][0-9]+ \(' content/ public/` finds
nothing — covers the h1 chips, the people index for unnamed people, and the notes
index); the idempotency test (`pipeline_output_is_idempotent`) still passes —
every label source (prefix-summed participant order, `display_name`, preview) is
deterministic.

---

## Edge cases

| Case | Behavior |
| --- | --- |
| Event, one Primary participant | `Birth of Harry Meowser (E0000)` |
| Event, only Family/Witness roles (marriage spouses) | all participants joined: `Marriage of Tom Meowser & Jane Meowser (E0002)` |
| Event, Primary + non-Primary people | primaries joined, then `& N other(s)`: `Marriage of Harry Meowser & 1 other (E0004)` |
| Event, zero person participants | event `description` if non-empty, else the bare event type — label `Graduation (E0009)`, title `Graduation` |
| Person with no names | `display_name()` returns their ID → the title is the bare ID and the Step 6 guard drops the chip: `I0005`; the people-index line drops its suffix too (Step 2): `- [I0005]` |
| Family, both parents named | `Tom Meowser & Jane Meowser (F0000)` |
| Family, one parent named | `Jane Meowser (F0001)` |
| Family, parents unnamed but child named | child's name |
| Family, no named member | bare `F0002` |
| Family, father == mother (data error) | rendered once |
| Family page Father/Mother property, unnamed parent | bare `I0002` — the `(<ID>)` suffix is dropped (dedupe), never `I0002 (I0002)` |
| Family, none of father/mother/child named | title = bare `F0002`; guard drops the chip |
| Note ≤ 12 words | verbatim, no ellipsis |
| Note > 12 words | first 12 words + `…` |
| Note empty / whitespace-only | bare `N0000` — in the index line, link labels, and page title alike |
| Note, type + text | title = `General: This is a biographical note about Harry Meowser.` |
| Note, type only (empty text) | title = the type alone, e.g. `General` |
| Note, text only (no type) | title = the preview alone |
| Note, neither type nor text | title = bare ID; guard drops the chip → `N0000` |
| Note with newlines / markdown | whitespace collapsed; markdown chars kept verbatim (documented simplification) |
| Media with description | `Portrait of Harry Meowser (M0000)` |
| Media without description | file name: `scan.pdf (M0000)`; no path → bare ID |
| Dangling references | already excluded from the index before labels are built — labels only exist for resolved refs |
| Two participants with identical display names (e.g. father/son both "John Smith") | dedupe by Gramps ID, not label; identical names may both appear — accepted |

## Out of scope (noted, deferred)

- **Family nav rows** (parents/siblings/partners/children) and **family children
  rows** already show names and carry `id` in frontmatter; rendering `(ID)` there
  is a template-only change, deferred.
- **Timeline bullets** are already fully elaborated (type, date, place,
  participants with roles); adding IDs is deferred.
- **Search semantics**: events gain participant-name searchability via their new
  titles (Step 3), notes gain type + content-word searchability (Step 4), families
  gain spouse-name searchability (Step 5); the other types' titles are unchanged.
