# Implementation Plan: Gramps-to-Zola CLI Tool

Source: `docs/research/gramps-to-zola-plan.md`

| # | Commit message | Logical unit | Key deliverables | Tests |
|---|---|---|---|---|
| 1 | `chore: scaffold cargo project with dependencies` | Project skeleton | `Cargo.toml`, `src/main.rs` (stub), `src/error.rs` | — |
| 2 | `feat: define data model and object types` | Data model | `src/model.rs` — structs, enums, `ObjectRef`, `GrampsDatabase`, `GrampsDatabase::gramps_id()`, `DateVal`, `Name`, `ParseMetadata` | Unit |
| 3 | `test: add gramps xml fixtures` | Test fixtures | `tests/fixtures/minimal.gramps`, `tests/fixtures/broken.gramps` | — |
| 4 | `feat: parse gramps xml into data model` | XML parser | `src/parser.rs` — `parse_file()` covering all 8 object types | Unit |
| 5 | `feat: resolve cross-references with reverse-link index` | Cross-reference index | `src/index.rs` — `build_index()`, `ResolvedIndex`, `IndexWarning`, by_handle + forward/reverse maps | Unit, Property-based |
| 6 | `feat: embed zola templates` | Embedded templates | `src/templates.rs` — 10 Tera template `const &str` constants | Smoke |
| 7 | `feat: scaffold zola project structure` | Zola project scaffolding | `src/zola_init.rs` — `scaffold()`, `copy_media()`, directory tree, `config.toml` with provenance | Unit |
| 8 | `feat: generate home and person pages` | Home + Person generator | `src/generator/mod.rs`, `src/generator/home.rs`, `src/generator/person.rs` — frontmatter helpers, home page, person index + item pages | Unit, Integration |
| 9 | `feat: generate family pages` | Family generator | `src/generator/family.rs` — family index + item pages | Unit, Integration |
| 10 | `feat: generate event pages` | Event generator | `src/generator/event.rs` — event index + item pages | Unit, Integration |
| 11 | `feat: generate place pages` | Place generator | `src/generator/place.rs` — place index + item pages | Unit, Integration |
| 12 | `feat: generate source pages` | Source generator | `src/generator/source.rs` — source index + item pages | Unit, Integration |
| 13 | `feat: generate media pages` | Media generator | `src/generator/media.rs` — media index + item pages | Unit, Integration |
| 14 | `feat: generate repository pages` | Repository generator | `src/generator/repository.rs` — repository index + item pages | Unit, Integration |
| 15 | `feat: generate note pages` | Note generator | `src/generator/note.rs` — note index + item pages | Unit, Integration |
| 16 | `feat: wire cli and orchestration` | CLI + orchestration | `src/cli.rs` (clap derive), `src/main.rs` (orchestration pipeline), `init_logging()` | Smoke, Integration |
| 17 | `test: end-to-end pipeline tests` | Integration tests | `tests/integration.rs` — full pipeline, idempotency, bidirectional link invariant | Integration, Property-based |
| 18 | `docs: readme and usage guide` | Documentation | `README.md` — purpose, quick start, usage, architecture | — |

## Notes

- Follow **incremental-development** workflow: implement → test → verify → commit each step before starting the next.
- Each commit uses **conventional commit** format.
- All steps build cleanly on previous steps — no skipping ahead.
- Step 9–15 (generators) are individual commits per user preference, one generator type per step.
