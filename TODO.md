# Implementation Plan: Fix `<rel>` Family Relationship Element Parsing

Source: `docs/research/rel-element-fix-plan.md`

Add parsing support for the standard GRAMPS `<rel type="..."/>` element inside `<family>`.
Replace the non-standard `<type>Married</type>` test fixture format with the DTD-compliant `<rel>` element.
Update tests and remove dead code.

## Prerequisites

- The workspace must be clean (`git status` clean, all existing tests pass).
- Rust toolchain with `cargo test`, `cargo clippy`, and `cargo fmt`.

## Steps

| # | Commit message | Logical unit | Key deliverables | Tests |
|---|---|---|---|---|
| 1 | `feat: add <rel> element handling to parser` | `<rel>` handler in `handle_start` and `handle_empty` | `src/parser.rs` — new `"rel"` arm in both `handle_start()` and `handle_empty()` that extracts `type` attribute into `family.rel_type` | Unit: all existing tests still pass (both `<type>` text path and new `<rel>` attr path work simultaneously) |
| 2 | `test: update minimal.gramps fixture to use standard <rel> format` | Test fixture update | `tests/fixtures/minimal.gramps` — replace `<type>Married</type>` with `<rel type="Married"/>` | Unit: `test_parse_minimal_success` still checks `fam.rel_type == "Married"`; family generator tests check `"Rel type"` frontmatter |
| 3 | `refactor: remove dead family branch from TextTarget::Type handler` | Dead code cleanup | `src/parser.rs` — remove `else if let Some(ref mut f) = st.current_family { f.rel_type = trimmed; }` from `handle_text()` | Unit: all existing tests pass (fixture no longer uses `<type>` inside families) |
| 4 | `test: add edge-case tests for <rel> element` | Edge-case tests | `src/parser.rs` — `test_rel_outside_family_is_ignored`, `test_rel_without_type_falls_back_to_empty`, `test_family_without_rel_has_empty_rel_type` | Unit: three new tests exercising edge cases |

## Ordering rationale

1. **Step 1 first** — Adding the `<rel>` handler is safe alongside the existing `<type>` text path. No tests break.
2. **Step 2 depends on Step 1** — The fixture now uses `<rel>`, which requires the handler added in Step 1.
3. **Step 3 depends on Step 2** — Removing the dead code is safe only after the fixture no longer uses `<type>` inside families.
4. **Step 4 after Step 1** — Edge-case tests validate the new `<rel>` handler. They can be added at any point after Step 1, but placing them last avoids interfering with the test/fixture/cleanup transition.

## Notes

- Follow **incremental-development** workflow: implement → test → verify → commit each step before starting the next.
- Each commit uses **conventional commit** format.
- `cargo clippy --all-targets --all-features -- -D warnings` and `cargo fmt --check` must pass on every step.
- After all steps, verify against a real `.gramps` file: `cargo run --release /path/to/data.gramps /tmp/test-site/` and confirm no `<rel>` warnings appear and family pages show correct relationship types.
