# Implementation Plan: Surface the Full Gramps Dataset

Source: `docs/research/surface-full-gramps-data-plan.md`

Full Phase 2 bundle: fix every parser defect (name display fallback, name/place/note type attributes, event years), allow absolute media paths, surface hidden fields (event roles, child relations, name extras), render images (media pages + person portraits), add family navigation + chronological timeline, enable search, add basic styling, and regression-net everything with a realistic fixture.

## Prerequisites

- Workspace clean (`git status` clean except this plan + TODO, all existing tests pass).
- Rust toolchain with `cargo test`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo fmt --check`.
- Follow **incremental-development** per step: implement → test → verify → commit, never start step N+1 with failing tests.

## Steps

| # | Commit message | Logical unit | Key deliverables | Tests |
| --- | --- | --- | --- | --- |
| 1 | `fix(parser): fall back to joined first+surname for display names and parse name type attribute` | Name display fallback + name type parsing | `src/parser.rs` (NameBuilder: read `type` attr; build `"First Surname"` fallback) | Unit |
| 2 | `fix(parser): read pname value attribute and placeobj type attribute` | Place name/type attribute parsing | `src/parser.rs` (`pname`/`placeobj` arms), `src/generator/place.rs` (property tests) | Unit |
| 3 | `fix(parser): read note type attribute` | Note type attribute parsing | `src/parser.rs` (NoteBuilder `type` attr, text target wins-only-if-empty) | Unit |
| 4 | `feat(parser): parse event years with chrono and syear fallback` | Event year parsing | `src/parser.rs` (`parse_year`, `syear_raw`, dateval end), `src/generator/event.rs` (ordering + syear-only display) | Unit, property-based |
| 5 | `fix(media): copy readable absolute media paths by default` | Absolute media path copying | `src/zola_init.rs` (`copy_one_media` absolute branch + self-copy guard), `README.md` media bullet | Unit |
| 6 | `feat(generator): prefer Birth Name for person titles/sort and label all names` | Birth Name preference + shared name helpers | `src/generator/name.rs` (new shared `preferred_name`/`display_name`/`sort_key`), `src/generator/person.rs` (`names_display` with type labels) | Unit |
| 7 | `feat(generator): list all life events with roles on person pages` | Person life events list | `src/generator/person.rs` (`extra.events`), `src/templates.rs` (`person.html` heading + role chips) | Unit |
| 8 | `feat(generator): show child relationship types on family pages` | Family children relations | `src/generator/family.rs` (`extra.children` with `rel`), `src/templates.rs` (`family.html`) | Unit |
| 9 | `feat(templates): render images on media pages and portraits on persons` | Image / portrait rendering | `src/zola_init.rs` (shared `media_copy_target`), `src/generator/media.rs` (`extra.image`), `src/generator/person.rs` (`extra.portrait`), `src/generator/mod.rs`, `src/main.rs`, `src/templates.rs` | Unit, smoke |
| 10 | `feat(generator): add family relationships to person pages` | Family navigation (parents/siblings/partners/children) | `src/generator/person.rs` (`extra.family`), `src/templates.rs` (`person.html` Family section) | Unit |
| 11 | `feat(timeline): add chronological site-wide timeline page` | Timeline generator | `src/generator/timeline.rs` (new), `src/generator/mod.rs`, `src/generator/home.rs` (Timeline link) | Unit, integration |
| 12 | `feat(search): enable search index and add search page` | Search index + page | `src/zola_init.rs` (`build_search_index = true`), `src/generator/search.rs` (new), `src/templates.rs` (`search.html`), `src/generator/mod.rs`, `src/main.rs` | Unit, smoke, integration |
| 13 | `feat(templates): extract shared base layout and add basic stylesheet` | Base layout + stylesheet | `src/templates.rs` (`base.html`, 11 pages extend it, TEMPLATES.len() → 12), `src/zola_init.rs` (`static/style.css`), gated `zola build` smoke in integration | Smoke, integration |
| 14 | `test: add realistic fixture and end-to-end assertions` | Realistic fixture + end-to-end suite | `tests/fixtures/realistic.gramps` (new, hermetic `@ABS_MEDIA@` substitution), `tests/fixtures/photos/` (reuse), `tests/integration.rs` | Integration |
| 15 | `docs: update README for media behavior and new features` | README rewrite | `README.md` (media behavior, security trust model, generated artefacts, features moved to done) | — |

## Ordering rationale

1. **Steps 1–4 (parser fidelity) first** — every later page renders person/place/event data, so the underlying data must be correct first.
2. **Step 5 (media) before Step 9 (images)** — `<img>` tags are only meaningful once files reach `static/media/`.
3. **Steps 6–9 (display) build on the parser** — Birth-Name preference (6) depends on the `type` attr fix (1); Step 9 depends on Step 5's copy decision.
4. **Steps 10–11 (navigation/timeline) after display** — they reuse the shared name helpers (6) and reverse-link index; Step 11 needs Step 4's years.
5. **Steps 12–13 (search/styling) last** — Step 13 refactors every template; Step 12's nav link lands in the Step 13 base layout.
6. **Steps 14–15 (fixture + README) final** — the fixture pins frontmatter shapes that Steps 6–12 change.

## Verification

After every step:

```bash
cargo test
cargo clippy --all-targets --all-features -- -D warnings
cargo fmt --check
```

After every generation-touching step (end-to-end sanity):

```bash
cargo run --release /home/tr/Documents/gramps_examples/data.gramps /tmp/phase2-site
cd /tmp/phase2-site && zola build
```

Confirm real names/place types appear in `public/` (People index shows no blank entries, places show names + types).
