# Implementation Plan: Use `zola init` Instead of Custom Scaffolding

Source: `docs/research/zola-init-migration-plan.md`

Migrate `zola_init::scaffold()` from manually creating the Zola project directory tree
to delegating skeleton creation to `zola init --force`, then overlaying our custom
`zola.toml`, templates, and content category directories on top.

## Prerequisites

- `zola` binary (≥ 0.23.x) must be on `$PATH` at runtime
- Existing unit tests in `zola_init.rs` updated gracefully skip when `zola` is absent

## Steps

| # | Commit message | Logical unit | Key deliverables | Tests |
|---|---|---|---|---|
| 1 | `feat: add ZolaBinaryNotFound error variant` | Error variant | `src/error.rs` — `#[error("zola binary not found…")] ZolaBinaryNotFound` | — |
| 2 | `feat: add zola_available test helper and graceful skip` | Test helpers | `src/zola_init.rs` — `zola_available()` helper; update all existing scaffold tests to return early when `zola` is absent | Unit: `zola_available` returns expected bool |
| 3 | `feat: replace custom zola scaffold with zola init` | Scaffold rewrite | `src/zola_init.rs` — revised `scaffold()` runs `zola init --force`, pipes 10 newlines to prompts, overwrites `zola.toml`, writes templates, creates category dirs; update unit tests for `zola.toml` + `sass/` + `themes/` assertions; update integration tests (`tests/integration.rs`) for `config.toml` → `zola.toml` | Unit, Integration |
| 4 | `feat: add stale config.toml cleanup and version compatibility check` | Stale cleanup + version guard | `src/zola_init.rs` — remove stale `config.toml` after `zola init`; verify `zola.toml` exists for Zola ≥ 0.23 check; `tests/integration.rs` — idempotency test with stale `config.toml` | Unit: `scaffold_removes_stale_config_toml`, `scaffold_detects_old_zola`; Integration |
| 5 | `docs: update docs for zola init migration` | Documentation | `docs/research/gramps-to-zola-plan.md` — update Design Decisions entry and Dependencies table; `README.md` — add `zola` prerequisite, reword usage; `src/zola_init.rs` — update module-level doc comment | — |

## Notes

- Follow **incremental-development** workflow: implement → test → verify → commit each step before starting the next.
- Each commit uses **conventional commit** format.
- Step 2 must come before Step 3 (the `zola_available()` helper is needed by the revised scaffold tests).
- Step 3 updates integration tests to expect `zola.toml` instead of `config.toml` so the full test suite passes after the scaffold rewrite.
- Unit tests for scaffold-related functionality skip gracefully (no-op) when `zola` is not on `$PATH`; `cargo test` passes everywhere.
