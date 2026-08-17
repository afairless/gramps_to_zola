# Migration Plan: Use `zola init` Instead of Custom Scaffolding

## Motivation

The current `zola_init::scaffold()` function manually creates the Zola project
directory tree, writes a default `config.toml`, and sets up category content
directories.  This duplicates logic that Zola itself manages through `zola init`.
By delegating project structure creation to the `zola` binary, we:

- Stay compatible with the installed version of Zola (directory layout, config
  file name, supported features).
- Automatically pick up new files/directories that future Zola versions expect
  (e.g. `sass/`, `themes/`, or changes in the config file format).
- Eliminate maintenance burden of mirroring Zola's init logic in Rust code.

## Current Behaviour (Baseline)

`zola_init::scaffold()` currently:

1. Checks if `output_dir` exists and is non-empty (errors without `--force`).
2. Creates `templates/`, `static/media/`, and 8 `content/<category>/` dirs
   manually via `fs::create_dir_all`.
3. Writes `config.toml` via `render_config()` — a hand-rolled TOML serializer
   that sets `base_url`, `title`, `compile_sass`, `build_search_index`, and the
   `[extra.generator]` provenance block.
4. Writes embedded Tera templates into `templates/`.

`copy_media()` is a separate concern and is **not** affected by this change.

## Target Behaviour

`zola_init::scaffold()` will:

1. **Pre-check** the output directory (non-empty + no `--force` → error, same as
   today).
2. Create the output directory if it doesn't exist.
3. **Run `zola init --force`** (without a `NAME` argument) inside the output
   directory, piping empty-string defaults to the interactive prompts.
   (`--force` is harmless on an empty dir; it is required because `zola init`
   refuses to run in an existing non-empty dir.)
   This produces the canonical Zola skeleton.
4. **Overlay** custom content on top of the skeleton:
   - Overwrite `zola.toml` with our custom config (including `[extra.generator]`
     provenance).
   - Write embedded Tera templates into `templates/`.
   - Create the 8 category directories under `content/`.
   - `copy_media()` remains unchanged.

## Behavioural Changes

| Aspect | Before | After |
|---|---|---|
| Config file name | `config.toml` | `zola.toml` (what Zola 0.23.x produces) |
| Config file origin | Custom `render_config()` | `zola init` skeleton → overwritten by our config |
| Directory tree | `content/`, `templates/`, `static/` only | Same + `sass/`, `themes/` (from `zola init`) |
| `compile_sass` | Explicitly `false` | `true` (default from `zola init`) → overwritten to `false` in our config |
| `base_url` | `""` | `"https://example.com"` (default from `zola init`) → overwritten to `""` in our config |
| `[markdown]` section | Absent | Present (from `zola init`'s `zola.toml`) → may persist if we *merge*; absent if we *overwrite* |
| Force semantics | Custom check in Rust | `zola init --force` handles skeleton overwrite; our pre-check remains for the initial guard |
| Runtime dependency | None beyond Rust toolchain | `zola` binary must be on `$PATH` at runtime |

## Approach: Overwrite vs Merge `zola.toml`

The simplest and most robust approach is to **completely overwrite** the
`zola.toml` that `zola init` produces.  Reasoning:

- Our `render_config()` already produces a valid, minimal config that works with
  our templates.
- We control every key explicitly rather than depending on Zola's default
  values, which could change between versions.
- The `[extra.generator]` provenance block is a core feature — it must always
  be present.
- Merging is fragile (what if Zola adds a required key in a future version?
  Our overwrite would remove it).

The `zola init` step serves one purpose: **getting the canonical directory
skeleton**.  The config file is just a byproduct that we replace.

## File-by-File Changes

### `src/zola_init.rs`

#### New dependencies

```rust
use std::process::Command;
```

#### Revised `scaffold()` signature (unchanged)

```rust
pub fn scaffold(
    output_dir: &Path,
    title: &str,
    metadata: &ParseMetadata,
    force: bool,
) -> Result<(), Error>
```

#### Logic

```rust
pub fn scaffold(
    output_dir: &Path,
    title: &str,
    metadata: &ParseMetadata,
    force: bool,
) -> Result<(), Error> {
    // 1. Pre-check: non-empty dir without --force
    if output_dir.exists() && !is_dir_empty(output_dir)? && !force {
        return Err(Error::OutputDirExists {
            path: output_dir.display().to_string(),
        });
    }

    // 2. Ensure output dir exists (zola init needs a dir to cd into)
    fs::create_dir_all(output_dir)?;

    // 3. Run `zola init --force` in the output directory.
    //    Pipe 10 newlines to answer prompts (URL, Sass compilation, search
    //    index, and any future prompts — extra newlines are harmless).
    info!("Running `zola init` in {} …", output_dir.display());
    let init_output = Command::new("zola")
        .args(["init", "--force"])
        .current_dir(output_dir)
        .stdin(std::process::Stdio::piped())
        .output()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                Error::ZolaBinaryNotFound
            } else {
                Error::Io(e)
            }
        })?;

    if !init_output.status.success() {
        let stderr = String::from_utf8_lossy(&init_output.stderr);
        return Err(Error::Other(format!(
            "zola init failed: {}",
            stderr.trim()
        )));
    }

    // 4. Verify that `zola init` produced a `zola.toml` (Zola >= 0.23).
    //    Older Zola versions produce `config.toml` instead, which would
    //    leave the site with two config files.
    if !output_dir.join("zola.toml").exists() {
        return Err(Error::Other(
            "zola init did not produce zola.toml — Zola >= 0.23 required"
                .into(),
        ));
    }

    // 5. Overwrite zola.toml with our custom config.
    fs::write(output_dir.join("zola.toml"), render_config(title, metadata)?)?;

    // 6. Write embedded templates.
    for (name, content) in templates::TEMPLATES {
        fs::write(output_dir.join("templates").join(name), content)?;
    }

    // 7. Create content category directories.
    for category in CATEGORIES {
        fs::create_dir_all(output_dir.join("content").join(category))?;
    }

    info!(
        "Scaffolded Zola project at {} ({} templates, {} content categories)",
        output_dir.display(),
        templates::TEMPLATES.len(),
        CATEGORIES.len(),
    );
    Ok(())
}
```

The interactive prompts need to be handled.  Since we pipe 10 newlines, we
need to write to stdin explicitly:

```rust
use std::io::Write;

// Inside the scaffold function, before reading output:
let mut child = Command::new("zola")
    .args(["init", "--force"])
    .current_dir(output_dir)
    .stdin(std::process::Stdio::piped())
    .stdout(std::process::Stdio::piped())
    .stderr(std::process::Stdio::piped())
    .spawn()
    .map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            Error::ZolaBinaryNotFound
        } else {
            Error::Io(e)
        }
    })?;

// Write 10 newlines to answer prompts and guard against future additions.
if let Some(mut stdin) = child.stdin.take() {
    stdin.write_all(b"\n\n\n\n\n\n\n\n\n\n")?;
}
// stdin is dropped here, closing the pipe.

let init_output = child.wait_with_output()?;
```

Alternatively, write the bytes before spawning by using `.stdin(...)` and
`.output()` — but `output()` doesn't let us write to stdin, so the
`.spawn()` + manual stdin write approach is required.

#### `render_config()` changes

The function currently writes `config.toml` content.  The content is the same,
but the file name changes to `zola.toml`.  The function stays the same — it
just serializes the TOML string.  The caller writes it to `zola.toml` instead
of `config.toml`.

No changes to `render_config()` itself — it produces the same config content,
just written to `zola.toml`.

#### `copy_media()` — no changes

Media copying is unaffected.  It writes to `static/media/` which `zola init`
already creates.

### `src/error.rs`

Add a new error variant for a missing `zola` binary:

```rust
#[error("zola binary not found on $PATH. Install zola (https://www.getzola.org) and ensure it is available.")]
ZolaBinaryNotFound,
```

### `src/main.rs` — no changes

The orchestration pipeline does not change.  `zola_init::scaffold()` is still
called at the same point.

### `src/cli.rs` — no changes

The CLI arguments stay the same.  Documentation can note the new prerequisite.

### Tests

#### Unit tests in `zola_init.rs`

The existing tests (`scaffold_creates_expected_tree`,
`scaffold_writes_provenance_config`, `scaffold_errors_on_non_empty_dir_without_force`,
`scaffold_allows_non_empty_dir_with_force`) need updating:

1. **`scaffold_creates_expected_tree`**: The skeleton now comes from `zola init`,
   so the assertions must expand:
   - `config.toml` → `zola.toml`
   - Add assertions for `sass/` and `themes/` dirs (from `zola init`)
   - The existing assertions for `static/media/`, content categories, and
     templates remain the same.

2. **`scaffold_writes_provenance_config`**:
   - `config.toml` → `zola.toml`
   - The TOML content assertions remain the same.

3. **`scaffold_errors_on_non_empty_dir_without_force`**: Unchanged logic.

4. **`scaffold_allows_non_empty_dir_with_force`**: Update to check `zola.toml`
   instead of `config.toml`, and verify the pre-existing `stale.txt` persists.

5. **`scaffold_removes_stale_config_toml`** (new): Create an output dir with a
   pre-existing `config.toml` and a `stale.txt`. Run scaffold with `--force`.
   Assert `config.toml` is removed, `zola.toml` exists, and `stale.txt`
   persists.

6. **`scaffold_detects_old_zola`** (new): Simulate an old Zola by creating an
   output dir with only `config.toml` (after `zola init`, delete `zola.toml`).
   Assert that scaffold returns an appropriate error about Zola >= 0.23.

**Important test concern**: Unit tests now require the `zola` binary to be
installed.  Options (to be decided):

- **A**: Make the tests `#[cfg(not(target_os = "windows"))]` or similar guard
  and require `zola` on CI.
- **B**: Refactor `scaffold()` to accept a `zola_init: impl Fn(&Path) -> Result<()>`
  dependency (strategy pattern) and inject a no-op in tests.  Overkill for one
  binary call.
- **C**: Mark the scaffold tests as `#[ignore]` by default and run them
  explicitly with `cargo test -- --ignored` or a feature flag.  Less ideal
  because tests won't run on `cargo test`.
- **D**: Add a `zola_init` call that can be skipped in tests by checking for
  the binary's presence and skipping gracefully if absent.

**Recommendation**: Option **A** — the scaffold unit tests should verify the
full `zola init` integration, so they need `zola` on the machine.  CI will
have `zola` installed.  Use `skip_if_zola_missing()` helper:

```rust
fn skip_if_zola_missing() {
    if std::process::Command::new("zola")
        .arg("--version")
        .output()
        .is_err()
    {
        eprintln!("skipping test: zola binary not found on $PATH");
        // Don't panic — just print and continue.
        // The test will fail informatively below.
    }
}
```

A cleaner approach: mark scaffold tests with a `zola_test` helper that returns
early (via `return` not `panic!`) if `zola` is absent:

```rust
/// Return `true` if the `zola` binary is available.
fn zola_available() -> bool {
    std::process::Command::new("zola")
        .arg("--version")
        .output()
        .is_ok()
}
```

Then in each scaffold test:

```rust
#[test]
fn scaffold_creates_expected_tree() {
    if !zola_available() {
        return; // skip gracefully
    }
    // ... test body
}
```

This way `cargo test` succeeds without `zola` installed but still runs the
tests when it is available.

#### Integration tests (`tests/integration.rs`)

The integration tests run the full binary, so they already require the `zola`
binary.  No change needed — but we must verify the test output assertions
expect `zola.toml` instead of `config.toml`.

In addition, add a test for **idempotency with stale `config.toml`**: run the
pipeline into a directory that already has a `config.toml` from an old version,
then re-run the pipeline and verify the output matches (modulo `parsed_at`).

## Migration of `config.toml` to `zola.toml`

Zola 0.23.x moved from `config.toml` to `zola.toml`.  Since we now delegate
skeleton creation to `zola init`, we adopt `zola.toml` as the config file name.
All places that reference `config.toml` must be updated:

| Location | Current reference | New reference |
|---|---|---|
| `zola_init.rs:scaffold()` | Writes `config.toml` | Writes `zola.toml` |
| `zola_init.rs:tests::scaffold_creates_expected_tree` | `out.join("config.toml")` | `out.join("zola.toml")` |
| `zola_init.rs:tests::scaffold_writes_provenance_config` | `out.join("config.toml")` | `out.join("zola.toml")` |
| `main.rs:run()` info message | (no file name mentioned) | (no change) |

## Edge Cases

| Edge case | Handling |
|---|---|
| `zola` binary not on `$PATH` | `Command::new("zola")` returns `ErrorKind::NotFound` → `Error::ZolaBinaryNotFound` with a clear install message |
| `zola init` fails for another reason (permissions, disk full) | Stderr captured, returned as `Error::Other` |
| Output dir doesn't exist | Created by `fs::create_dir_all(output_dir)?` before `zola init` |
| `--force` + pre-existing content | Pre-check passes; `zola init --force` overwrites skeleton; our overlays overwrite templates, config, and content dirs |
| `zola` version < 0.23.x (produces `config.toml` not `zola.toml`) | After `zola init`, verify `zola.toml` exists; if only `config.toml` is present, return `Error::Other` with message about Zola >= 0.23 required |
| Old `config.toml` left over from a previous run without `zola init` | With `--force`, pre-check passes, `zola init` writes `zola.toml`, we overwrite it — `config.toml` would remain as stale file. **Mitigation**: remove `config.toml` if it exists after `zola init` |
| Running inside a non-empty directory with existing Zola project | `zola init --force` handles it; our overlays update templates and content |
| Running without `--force` on a directory containing an old `config.toml` | Pre-check catches non-empty dir → `Error::OutputDirExists` |

## Stale `config.toml` Cleanup

After `zola init` writes `zola.toml`, any pre-existing `config.toml` (from an
older version of the tool) would remain as stale/orphaned file.  Add:

```rust
// Remove stale config.toml from older versions
let config_toml = output_dir.join("config.toml");
if config_toml.exists() {
    fs::remove_file(&config_toml)?;
}
```

This ensures a clean migration path for users upgrading from a pre-migration
version.

## Documentation Changes

### `docs/research/gramps-to-zola-plan.md`

Update the **Design Decisions** table entry for "Zola project init":

| Current | New |
|---|---|
| Generate `config.toml`, `content/`, `templates/`, `static/` programmatically | Run `zola init` to produce the canonical skeleton; overlay `zola.toml`, templates, and category content dirs |

Update the **Dependencies** table — add note about runtime dependency on the
`zola` binary.

### `README.md`

- Add `zola` to the prerequisites section.
- Reword the Quick start intro: remove "used after generation" phrasing and
  clarify that `zola` is required both during generation (for `zola init`)
  and after generation (for `zola serve` / `zola build`).

### `src/zola_init.rs` module doc

Update the module-level doc comment to describe the new two-phase approach
(`zola init` + overlay).

## Implementation Steps

Each step is one commit following the incremental-development workflow.

| Step | Commit message | Deliverables | Tests |
|---|---|---|---|
| 1 | `feat: add ZolaBinaryNotFound error variant` | `error.rs`: `#[error("zola binary not found...")] ZolaBinaryNotFound` | — |
| 2a | `feat: add zola_available test helper and graceful skip` | `zola_init.rs`: add `zola_available()` helper; update existing scaffold tests to skip gracefully when `zola` absent | Unit: `zola_available` returns expected bool |
| 2b | `feat: replace custom zola scaffold with zola init` | `zola_init.rs`: revised `scaffold()` that runs `zola init --force` + overlays; scaffolding logging | Unit tests updated for `zola.toml` + `sass/` + `themes/` assertions; graceful skip when `zola` absent |
| 3 | `feat: add stale config.toml cleanup and version compatibility check` | Stale `config.toml` removal; `zola.toml` existence verification after `zola init` | Unit: `scaffold_removes_stale_config_toml`, `scaffold_detects_old_zola` |
| 4 | `docs: update docs for zola init migration` | `gramps-to-zola-plan.md`: update design decisions entry; `README.md`: add `zola` prerequisite and reword "used after generation" | — |

## Decisions (Confirmed)

The following decisions were made with the project maintainer:

1. **Stale `config.toml` cleanup: Auto-delete.**  After `zola init` writes
   `zola.toml`, any pre-existing `config.toml` is silently removed.  This
   provides a clean migration path with no user friction.

2. **Test skip strategy: Graceful skip.**  Scaffold tests return early (no-op)
   when the `zola` binary is not on `$PATH`.  `cargo test` passes everywhere;
   scaffold-specific tests only run when `zola` is available.

3. **Interactive prompts: Write extra newlines.**  Instead of exactly 3
   newlines matching Zola 0.23.3's prompts, write 10 newlines.  Extra ones are
   ignored by Zola but guard against future versions adding more prompts.
