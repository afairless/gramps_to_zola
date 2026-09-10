# Implementation Plan: Natural-Language Labels for Every Gramps Object Reference

Source: `docs/research/natural-language-reference-labels-plan.md`

Phase 3: every cross-reference to a Gramps object on the generated site shows the
Gramps ID **and** a human-language description. Covers `[extra.links]` /
`[extra.referenced_by]` on all 8 item-page types, all 8 section indexes, the family
page's Father/Mother properties, and the event / note / family page titles (removing
the h1 double-ID wart). Root cause is `links_table()` in `src/generator/mod.rs`,
which labels every link entry with the bare Gramps ID; section indexes and page
titles are individually deficient. Scope and format decisions were confirmed by the
user on 2026-09-10 (see the plan's Status section).

## Prerequisites

- Workspace clean except this plan + `TODO.md`; all existing tests pass
  (currently: `docs/research/natural-language-reference-labels-plan.md` untracked).
- Rust toolchain with `cargo test`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo fmt --check`.
- Follow **incremental-development** per step: implement → test → verify → commit,
  never start step N+1 with failing tests.

## Steps

| # | Commit message | Logical unit | Key deliverables | Tests |
| --- | --- | --- | --- | --- |
| 1 | `feat(generator): add shared label and event-participant helpers` | Shared label helpers | `src/generator/label.rs` (new: `note_preview`, `family_description`, `media_description`, `event_participants`, `event_description`, `object_description`, `link_label`); `src/generator/timeline.rs` refactored to consume `event_participants` (behavior identical) | Unit |
| 2 | `feat(generator): elaborate links and referenced-by labels site-wide` | Links / Referenced-by labels | `src/generator/mod.rs` (`links_table` takes `idx`, labels via `link_label`; 16 call sites updated), `src/generator/person.rs` (people-index label routed through `link_label` — dedupes unnamed `I0005 (I0005)`), `tests/integration.rs` | Unit, integration |
| 3 | `feat(generator): add participant names to event labels and titles` | Event index labels + page titles | `src/generator/event.rs` (`index_label` via `link_label`, page title = `event_description`); `tests/fixtures/realistic.gramps` role changes on `E0004` (Harry `Family`→`Primary`, Luna `Family`→`Witness`) + knock-on assertions | Unit, integration |
| 4 | `feat(generator): show note previews in section index and page titles` | Note index previews + page titles | `src/generator/note.rs` (index line via `link_label` with `note_preview(text, 12)`; title `"{type}: {preview}"` with fallbacks) | Unit, integration |
| 5 | `feat(generator): elaborate family index, properties, and page title` | Family index labels, Father/Mother, title | `src/generator/family.rs` (index label + title via `family_description`; Father/Mother properties via `display_name` with ID-suffix dedupe; drop `person_display_for_handle` / `family_display_name`) | Unit, integration |
| 6 | `feat(templates): drop redundant gramps-id chip when title is the id` | H1 chip template guard | `src/templates.rs` (all 8 item templates render the `({{ gramps_id }})` span only when `page.title != page.extra.gramps_id`) | Smoke |
| 7 | `feat(generator): fall back to media file name in titles and labels` | Media description fallback | `src/generator/media.rs` (`display_title` falls back to file name before ID; index/title via `media_description`) | Unit |
| 8 | `docs: document natural-language reference labels` | README update + full verification | `README.md` (frontmatter example labels, descriptive titles note); regenerate both fixtures and `zola build` | — |

## Ordering rationale

1. **Step 1 (shared helpers) first** — `link_label`, `event_description`,
   `family_description`, `media_description`, and `note_preview` are consumed by
   every later step; `event_participants` is extracted from the timeline so
   Step 3 can reuse it without behavior change.
2. **Step 2 (links tables) next** — `links_table` is the single site-wide fix and
   feeds the lower-on-the-page Links / Referenced-by sections on every item page;
   the people-index dedupe piggybacks on `link_label`.
3. **Steps 3–5 (per-type generators) after** — each swaps its index label and page
   title to the shared helpers; Step 3 also extends the realistic fixture so the
   `& N other(s)` branch is exercised end-to-end (unit-tested only today).
4. **Step 6 (template guard) after the titles** — only makes sense once titles are
   meaningful; it sanitizes the remaining bare-ID fallback cases and any unnamed
   persons.
5. **Step 7 (media) next** — `media_description` fallback for objects without a
   description; links labels already handled by Step 2.
6. **Step 8 (docs + verification) final** — pins the new label shapes in README and
   re-runs the full toolchain plus a real `zola build` on both fixtures.

## Edge-case behavior (see plan for the full table)

- Event labels: Primary-role people joined `" & "`, plus `" & N other(s)"` when
  non-Primary people exist; fallback to all participants, then event description,
  then bare event type.
- Family labels: both parents → one parent → first child → bare ID; unnamed members
  skipped; duplicate father == mother rendered once.
- Note preview: first ~12 words, whitespace-collapsed, `…` only when truncated;
  empty notes fall back to the bare ID.
- The `(<id>)` suffix is dropped whenever the description is empty **or equals the
  Gramps ID** — never `I0000 (I0000)` — in link labels, index lines, properties,
  and titles alike.

## Out of scope (deferred, noted in plan)

- Family nav rows / family children rows `(ID)` suffix (template-only change).
- Timeline bullet IDs (already fully elaborated).
- Search semantics (events/notes/families gain searchability implicitly via their
  new titles).

## Verification

After every step:

```bash
cargo test
cargo clippy --all-targets --all-features -- -D warnings
cargo fmt --check
```

Final end-to-end (Step 8):

```bash
cargo run --release tests/fixtures/minimal.gramps /tmp/labels-minimal
cd /tmp/labels-minimal && zola build
cargo run --release tests/fixtures/realistic.gramps /tmp/labels-realistic
```

Inspect: Events index shows `Birth of Harry Meowser (E0000)`-style lines (incl.
`Marriage of Harry Meowser & 1 other (E0004)`); Notes index shows previews (empty
notes `- [N0000]`); no bare `E…`/`N…`/`I…` labels remain in any
`content/*/*.md` `label` field; h1s read `Birth of Harry Meowser (E0000)`,
`General: This is a biographical note about Harry Meowser. (N0000)`,
`Tom Meowser & Jane Meowser (F0000)`; no page or index line doubles its ID
(`grep -rnE '\([A-Z][0-9]+ \(' content/ public/` finds nothing); the idempotency
test (`pipeline_output_is_idempotent`) still passes.
