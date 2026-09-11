//! End-to-end pipeline tests.
//!
//! These run the compiled binary against `tests/fixtures/minimal.gramps`
//! and verify properties of the *generated output*:
//!
//! 1. **Full pipeline** — the output tree exists and a known page's
//!    frontmatter matches the expected content.
//! 2. **Idempotency** — running the tool twice with the same input and
//!    output specification produces byte-identical output (modulo the
//!    run-time `parsed_at` provenance timestamp in `zola.toml`).
//! 3. **Bidirectional link invariant** — for every link on every generated
//!    page there is a reciprocal "referenced by" entry on the target page,
//!    and vice versa.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The .gramps fixture used by every test here.
const FIXTURE: &str = "tests/fixtures/minimal.gramps";

/// Helper: return a command for the compiled binary.
fn binary() -> Command {
    let bin = assert_cmd::cargo::cargo_bin("gramps_to_zola");
    Command::new(bin)
}

/// Run the full pipeline on `FIXTURE` into `out`. Panics on failure with
/// the captured stderr for diagnostics.
fn run_pipeline(out: &Path, extra_args: &[&str]) {
    let output = binary()
        .arg(FIXTURE)
        .arg(out)
        .args(extra_args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "pipeline failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// Return `true` if the `zola` binary is available on `$PATH`.
///
/// Build-smoke tests skip gracefully when it is absent, so `cargo test`
/// passes on machines without Zola installed.
fn zola_available() -> bool {
    std::process::Command::new("zola")
        .arg("--version")
        .output()
        .is_ok()
}

/// Extract the TOML frontmatter from a generated `.md` file.
fn frontmatter(path: &Path) -> toml::Value {
    let raw = fs::read_to_string(path).expect("page file readable");
    let front = raw
        .strip_prefix("+++\n")
        .and_then(|rest| rest.split_once("\n+++"))
        .map(|(front, _)| front)
        .unwrap_or_else(|| panic!("no frontmatter in {}", path.display()));
    toml::from_str(front).unwrap_or_else(|e| panic!("invalid TOML in {}: {e}", path.display()))
}

/// ---------------------------------------------------------------------------
/// 1. Full pipeline
/// ---------------------------------------------------------------------------

#[test]
fn full_pipeline_generates_expected_person_page() {
    let tmp = tempfile::tempdir().unwrap();
    // Default args: media copying is exercised too (the fixture now has a
    // real file at tests/fixtures/photos/harry_meowser.jpg).
    run_pipeline(tmp.path(), &[]);

    let out = tmp.path();
    assert!(out.join("zola.toml").is_file(), "zola.toml missing");
    assert!(
        out.join("static/media/harry_meowser.jpg").is_file(),
        "media file not copied into static/media/"
    );

    let person_path = out.join("content/people/i0000.md");
    assert!(person_path.is_file(), "person page missing");

    let front = frontmatter(&person_path);
    assert_eq!(front["title"].as_str(), Some("Harry Meowser"));
    assert_eq!(front["template"].as_str(), Some("person.html"));
    assert_eq!(front["extra"]["gramps_id"].as_str(), Some("I0000"));

    // Properties derived from the person's events and names.
    let props = &front["extra"]["properties"];
    assert_eq!(props["Gender"].as_str(), Some("Male"));
    assert_eq!(props["Birth"].as_str(), Some("1867-03-15, Whiskerton"));
    assert_eq!(props["Death"].as_str(), Some("1934-01-02, Whiskerton"));
    assert_eq!(props["Names"].as_str(), Some("Name: Harry Meowser"));

    // Outgoing links: the family Harry is a child of, his birth/death
    // events, and his note — all labels elaborated with descriptions.
    let links = &front["extra"]["links"];
    let families = links["families"].as_array().unwrap();
    assert_eq!(families.len(), 1);
    assert_eq!(
        families[0]["label"].as_str(),
        Some("Tom Meowser & Jane Meowser (F0000)")
    );
    assert_eq!(families[0]["url"].as_str(), Some("/families/f0000/"));

    let events = links["events"].as_array().unwrap();
    assert_eq!(events.len(), 2, "birth + death events expected");
    assert_eq!(
        events[0]["label"].as_str(),
        Some("Birth of Harry Meowser (E0000)")
    );
    assert_eq!(events[0]["url"].as_str(), Some("/events/e0000/"));
    assert_eq!(
        events[1]["label"].as_str(),
        Some("Death of Harry Meowser (E0001)")
    );
    assert_eq!(events[1]["url"].as_str(), Some("/events/e0001/"));

    let notes = links["notes"].as_array().unwrap();
    assert_eq!(notes.len(), 1);
    assert_eq!(
        notes[0]["label"].as_str(),
        Some("This is a biographical note about Harry Meowser. (N0000)")
    );
    assert_eq!(notes[0]["url"].as_str(), Some("/notes/n0000/"));

    // Incoming links: the family references Harry as a child.
    let referenced_by = &front["extra"]["referenced_by"];
    let families = referenced_by["families"].as_array().unwrap();
    assert_eq!(families.len(), 1);
    assert_eq!(
        families[0]["label"].as_str(),
        Some("Tom Meowser & Jane Meowser (F0000)")
    );
    assert_eq!(families[0]["url"].as_str(), Some("/families/f0000/"));
}

#[test]
fn full_pipeline_generates_expected_event_page() {
    let tmp = tempfile::tempdir().unwrap();
    run_pipeline(tmp.path(), &[]);

    let event_path = tmp.path().join("content/events/e0000.md");
    assert!(event_path.is_file(), "event page missing");
    let front = frontmatter(&event_path);
    assert_eq!(front["title"].as_str(), Some("Birth of Harry Meowser"));
    assert_eq!(front["template"].as_str(), Some("event.html"));
    assert_eq!(front["extra"]["gramps_id"].as_str(), Some("E0000"));

    // Outgoing links: place + note, labeled with descriptions.
    let links = &front["extra"]["links"];
    let places = links["places"].as_array().unwrap();
    assert_eq!(places.len(), 1);
    assert_eq!(places[0]["label"].as_str(), Some("Whiskerton (P0000)"));
    assert_eq!(places[0]["url"].as_str(), Some("/places/p0000/"));
    let notes = links["notes"].as_array().unwrap();
    assert_eq!(
        notes[0]["label"].as_str(),
        Some("This is a biographical note about Harry Meowser. (N0000)")
    );

    // Incoming: the Primary participant.
    let referenced_by = &front["extra"]["referenced_by"];
    let people = referenced_by["people"].as_array().unwrap();
    assert_eq!(people.len(), 1);
    assert_eq!(people[0]["label"].as_str(), Some("Harry Meowser (I0000)"));
    assert_eq!(people[0]["url"].as_str(), Some("/people/i0000/"));
}

#[test]
fn full_pipeline_generates_events_index_with_participant_labels() {
    let tmp = tempfile::tempdir().unwrap();
    run_pipeline(tmp.path(), &[]);

    let events_path = tmp.path().join("content/events/_index.md");
    assert!(events_path.is_file(), "events index missing");
    let raw = fs::read_to_string(&events_path).unwrap();
    let markdown = raw.split_once("\n+++\n").unwrap().1;
    let lines: Vec<&str> = markdown.lines().collect();
    assert_eq!(lines.len(), 3, "one line per fixture event");
    assert_eq!(
        lines[0],
        "- [Birth of Harry Meowser (E0000)](/events/e0000/)"
    );
    // Marriage has only a Family-role participant: fall back to all.
    assert_eq!(
        lines[1],
        "- [Marriage of Jane Meowser (E0002)](/events/e0002/)"
    );
    assert_eq!(
        lines[2],
        "- [Death of Harry Meowser (E0001)](/events/e0001/)"
    );
}

#[test]
fn full_pipeline_generates_notes_index_with_previews() {
    let tmp = tempfile::tempdir().unwrap();
    run_pipeline(tmp.path(), &[]);

    let notes_path = tmp.path().join("content/notes/_index.md");
    assert!(notes_path.is_file(), "notes index missing");
    let raw = fs::read_to_string(&notes_path).unwrap();
    let markdown = raw.split_once("\n+++\n").unwrap().1;
    let lines: Vec<&str> = markdown.lines().collect();
    assert_eq!(lines.len(), 2, "one line per fixture note");
    assert_eq!(
        lines[0],
        "- [This is a biographical note about Harry Meowser. (N0000)](/notes/n0000/)"
    );
    assert_eq!(
        lines[1],
        "- [Family history note for the Meowser family. (N0001)](/notes/n0001/)"
    );
}

#[test]
fn full_pipeline_generates_families_index_with_spouse_labels() {
    let tmp = tempfile::tempdir().unwrap();
    run_pipeline(tmp.path(), &[]);

    let families_path = tmp.path().join("content/families/_index.md");
    assert!(families_path.is_file(), "families index missing");
    let raw = fs::read_to_string(&families_path).unwrap();
    let markdown = raw.split_once("\n+++\n").unwrap().1;
    assert_eq!(
        markdown,
        "- [Tom Meowser & Jane Meowser (F0000)](/families/f0000/)\n"
    );
}

#[test]
fn full_pipeline_generates_family_page_with_named_properties() {
    let tmp = tempfile::tempdir().unwrap();
    run_pipeline(tmp.path(), &[]);

    let family_path = tmp.path().join("content/families/f0000.md");
    assert!(family_path.is_file(), "family page missing");
    let front = frontmatter(&family_path);
    assert_eq!(front["title"].as_str(), Some("Tom Meowser & Jane Meowser"));
    assert_eq!(
        front["extra"]["properties"]["Father"].as_str(),
        Some("Tom Meowser (I0002)")
    );
    assert_eq!(
        front["extra"]["properties"]["Mother"].as_str(),
        Some("Jane Meowser (I0001)")
    );
}

#[test]
fn full_pipeline_generates_timeline_page() {
    let tmp = tempfile::tempdir().unwrap();
    run_pipeline(tmp.path(), &[]);

    let timeline_path = tmp.path().join("content/timeline/_index.md");
    assert!(timeline_path.is_file(), "timeline page missing");

    let front = frontmatter(&timeline_path);
    assert_eq!(front["title"].as_str(), Some("Timeline"));
    assert_eq!(front["template"].as_str(), Some("section.html"));

    // One bullet per event, chronologically: Birth (1867) before Marriage
    // (1890) before Death (1934). Participants are resolved to their
    // preferred display names and carry their roles.
    let raw = fs::read_to_string(&timeline_path).unwrap();
    let markdown = raw.split_once("\n+++\n").unwrap().1;
    let lines: Vec<&str> = markdown.lines().collect();
    assert_eq!(lines.len(), 3, "one bullet per fixture event");
    assert_eq!(
        lines[0],
        "- **1867-03-15** Birth — Whiskerton: Harry Meowser (Primary)"
    );
    assert_eq!(lines[1], "- **1890-06-01** Marriage: Jane Meowser (Family)");
    assert_eq!(
        lines[2],
        "- **1934-01-02** Death — Whiskerton: Harry Meowser (Primary)"
    );
}

#[test]
fn full_pipeline_generates_search_page() {
    let tmp = tempfile::tempdir().unwrap();
    run_pipeline(tmp.path(), &[]);

    let search_path = tmp.path().join("content/search.md");
    assert!(search_path.is_file(), "search page missing");

    let front = frontmatter(&search_path);
    assert_eq!(front["title"].as_str(), Some("Search"));
    assert_eq!(front["template"].as_str(), Some("search.html"));
    // The search page must never match itself in its own results.
    assert_eq!(front["searchable"].as_bool(), Some(false));

    // The body is empty: the search UI lives entirely in the template.
    let raw = fs::read_to_string(&search_path).unwrap();
    let body = raw.split_once("\n+++\n").unwrap().1;
    assert_eq!(body, "");
}

#[test]
fn full_pipeline_generates_note_page_with_body() {
    let tmp = tempfile::tempdir().unwrap();
    run_pipeline(tmp.path(), &[]);

    let note_path = tmp.path().join("content/notes/n0000.md");
    let raw = fs::read_to_string(&note_path).unwrap();
    let front = frontmatter(&note_path);
    assert_eq!(
        front["title"].as_str(),
        Some("General: This is a biographical note about Harry Meowser.")
    );
    assert_eq!(front["template"].as_str(), Some("note.html"));
    assert_eq!(
        front["extra"]["properties"]["Note type"].as_str(),
        Some("General")
    );

    // The note text is the Markdown body.
    let body = raw.split_once("\n+++\n").unwrap().1;
    assert_eq!(body, "This is a biographical note about Harry Meowser.");

    // Incoming links: everyone referencing the note carries a description.
    let referenced_by = &front["extra"]["referenced_by"];
    let people = referenced_by["people"].as_array().unwrap();
    assert_eq!(people[0]["label"].as_str(), Some("Harry Meowser (I0000)"));
    let events = referenced_by["events"].as_array().unwrap();
    assert_eq!(
        events[0]["label"].as_str(),
        Some("Birth of Harry Meowser (E0000)")
    );
    let places = referenced_by["places"].as_array().unwrap();
    assert_eq!(places[0]["label"].as_str(), Some("Whiskerton (P0000)"));
    let sources = referenced_by["sources"].as_array().unwrap();
    assert_eq!(
        sources[0]["label"].as_str(),
        Some("Meowser Family Bible (S0000)")
    );
    let repositories = referenced_by["repositories"].as_array().unwrap();
    assert_eq!(
        repositories[0]["label"].as_str(),
        Some("Whiskerton Historical Archive (R0000)")
    );
}

/// ---------------------------------------------------------------------------
/// 1b. Zola build smoke (shared base layout + stylesheet)
/// ---------------------------------------------------------------------------
///
/// The generated site must build with the real `zola` binary — this is
/// the only test that catches template `{% extends %}`/`{% block %}`
/// breakage (e.g. a missing `base.html` in the registry) that Tera only
/// reports at build time. Gated on `zola_available()`; without the gate
/// `cargo test` would fail on machines without Zola.
#[test]
fn generated_site_builds_with_zola() {
    if !zola_available() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    run_pipeline(tmp.path(), &[]);

    let output = Command::new("zola")
        .arg("build")
        .current_dir(tmp.path())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "zola build failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    // The base layout links the scaffolded stylesheet, and the rendered
    // home page carries the nav + footer the layout provides.
    assert!(
        tmp.path().join("public/style.css").is_file(),
        "public/style.css missing after build"
    );
    let home = fs::read_to_string(tmp.path().join("public/index.html")).unwrap();
    assert!(home.contains("rel=\"stylesheet\" href=\"/style.css\""));
    assert!(
        home.contains("href=\"/timeline/\""),
        "home nav missing timeline link"
    );
    assert!(
        home.contains("href=\"/search/\""),
        "home nav missing search link"
    );
}

/// ---------------------------------------------------------------------------
/// 2. Idempotency
/// ---------------------------------------------------------------------------

#[test]
fn pipeline_output_is_idempotent() {
    let run_a = tempfile::tempdir().unwrap();
    let run_b = tempfile::tempdir().unwrap();
    run_pipeline(run_a.path(), &[]);
    run_pipeline(run_b.path(), &[]);

    // Same set of output files, byte-identical content — except zola.toml,
    // whose `parsed_at` provenance timestamp legitimately differs per run.
    let files_a = all_files(run_a.path());
    let files_b = all_files(run_b.path());
    assert_eq!(files_a, files_b, "output file sets differ between runs");

    for rel in &files_a {
        let bytes_a = fs::read(run_a.path().join(rel)).unwrap();
        let bytes_b = fs::read(run_b.path().join(rel)).unwrap();
        if bytes_a == bytes_b {
            continue;
        }
        // The only permitted difference: the run-time timestamp in zola.toml.
        assert_eq!(
            rel.as_path(),
            Path::new("zola.toml"),
            "output differs at {rel:?}"
        );
        assert_eq!(
            config_without_timestamp(&bytes_a),
            config_without_timestamp(&bytes_b),
            "zola.toml differs beyond the parsed_at timestamp"
        );
    }
}

/// All files under `root`, as paths relative to `root`, sorted.
fn all_files(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                files.push(path.strip_prefix(root).unwrap().to_path_buf());
            }
        }
    }
    files.sort();
    files
}

/// Parse zola.toml bytes with the `parsed_at` value blanked, so two runs
/// can be compared structurally.
fn config_without_timestamp(raw: &[u8]) -> toml::Value {
    let raw_str = std::str::from_utf8(raw).expect("zola.toml is valid UTF-8");
    let mut config: toml::Value = toml::from_str(raw_str).unwrap();
    let generator = config
        .as_table_mut()
        .unwrap()
        .get_mut("extra")
        .unwrap()
        .as_table_mut()
        .unwrap()
        .get_mut("generator")
        .unwrap()
        .as_table_mut()
        .unwrap();
    generator.insert("parsed_at".into(), toml::Value::String("<run-time>".into()));
    config
}

/// ---------------------------------------------------------------------------
/// 3. Stale config.toml cleanup
/// ---------------------------------------------------------------------------

#[test]
fn pipeline_removes_stale_config_toml() {
    // Run the pipeline into a dir that already has a stale config.toml
    // (from an older version of the tool). The stale file must be removed
    // and the output must be identical to a fresh run.
    let stale_dir = tempfile::tempdir().unwrap();
    fs::write(stale_dir.path().join("config.toml"), "old config").unwrap();

    let output = binary()
        .arg(FIXTURE)
        .arg(stale_dir.path())
        .arg("--no-media")
        .arg("--force")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stale-dir run failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    // The stale config.toml must be gone.
    assert!(!stale_dir.path().join("config.toml").exists());
    assert!(stale_dir.path().join("zola.toml").is_file());

    // Fresh run for comparison.
    let fresh_dir = tempfile::tempdir().unwrap();
    let output = binary()
        .arg(FIXTURE)
        .arg(fresh_dir.path())
        .arg("--no-media")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "fresh run failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    // The file sets must be identical.
    let stale_files = all_files(stale_dir.path());
    let fresh_files = all_files(fresh_dir.path());
    assert_eq!(
        stale_files, fresh_files,
        "stale-dir and fresh-dir file sets differ"
    );

    // Byte-identical content except for the parsed_at timestamp.
    for rel in &stale_files {
        let stale_bytes = fs::read(stale_dir.path().join(rel)).unwrap();
        let fresh_bytes = fs::read(fresh_dir.path().join(rel)).unwrap();
        if stale_bytes == fresh_bytes {
            continue;
        }
        assert_eq!(
            rel.as_path(),
            Path::new("zola.toml"),
            "output differs at {rel:?}"
        );
        assert_eq!(
            config_without_timestamp(&stale_bytes),
            config_without_timestamp(&fresh_bytes),
            "zola.toml differs beyond the parsed_at timestamp"
        );
    }
}

/// ---------------------------------------------------------------------------
/// 4. Bidirectional link invariant
/// ---------------------------------------------------------------------------

#[test]
fn bidirectional_link_invariant_holds_for_every_page() {
    let tmp = tempfile::tempdir().unwrap();
    run_pipeline(tmp.path(), &[]);

    let content_dir = tmp.path().join("content");

    // Map every generated page URL to its parsed frontmatter.
    let mut pages: std::collections::BTreeMap<String, toml::Value> = Default::default();
    for rel in all_files(&content_dir) {
        let path = content_dir.join(&rel);
        let front = frontmatter(&path);
        let url = content_file_to_url(&rel);
        pages.insert(url, front);
    }

    // Every link on a page must be reciprocated by a "referenced by" entry
    // on the target page pointing back at the source.
    for (url, front) in &pages {
        let Some(links) = front.get("extra").and_then(|e| e.get("links")) else {
            continue; // home and section index pages carry no links
        };
        for entry in link_entries(links) {
            let target_url = entry["url"].as_str().expect("link url");
            let target_path = content_dir.join(url_to_content_path(target_url));
            assert!(
                target_path.exists(),
                "page {url} links to missing target {target_url} (path {target_path:?})"
            );
            let target = pages
                .get(target_url)
                .unwrap_or_else(|| panic!("page {url} links to ungenerated {target_url}"));
            let referenced_by = target
                .get("extra")
                .and_then(|e| e.get("referenced_by"))
                .expect("target page has no referenced_by section");
            assert!(
                link_entries(referenced_by)
                    .iter()
                    .any(|e| e["url"].as_str() == Some(url)),
                "link {target_url} from {url} is not reciprocated on {target_url}"
            );
        }
    }

    // And conversely: every "referenced by" entry on a page must be a link
    // on the source page.
    for (url, front) in &pages {
        let Some(referenced_by) = front.get("extra").and_then(|e| e.get("referenced_by")) else {
            continue;
        };
        for entry in link_entries(referenced_by) {
            let source_url = entry["url"].as_str().expect("referenced-by url");
            let source = pages
                .get(source_url)
                .unwrap_or_else(|| panic!("page {url} is referenced by ungenerated {source_url}"));
            let links = source
                .get("extra")
                .and_then(|e| e.get("links"))
                .expect("source page has no links section");
            assert!(
                link_entries(links)
                    .iter()
                    .any(|e| e["url"].as_str() == Some(url)),
                "referenced_by {source_url} on {url} is not reciprocated on {source_url}"
            );
        }
    }
}

/// Flatten every `[{ id, label, url }, ...]` array in a links/referenced_by
/// table into a single list of entries.
fn link_entries(links: &toml::Value) -> Vec<&toml::Value> {
    links
        .as_table()
        .expect("links table")
        .values()
        .flat_map(|arr| arr.as_array().expect("links array").iter())
        .collect()
}

/// Map a content-relative file path to its site URL, e.g.
/// `people/i0000.md` → `/people/i0000/`, `people/_index.md` → `/people/`,
/// `_index.md` → `/`.
fn content_file_to_url(rel: &Path) -> String {
    let parent = rel
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    let stem = rel
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    if parent.is_empty() {
        if stem == "_index" {
            "/".to_string()
        } else {
            format!("/{stem}/")
        }
    } else if stem == "_index" {
        format!("/{parent}/")
    } else {
        format!("/{parent}/{stem}/")
    }
}

/// Map a site URL back to its content-relative file path, e.g.
/// `/people/i0000/` → `people/i0000.md`, `/people/` → `people/_index.md`,
/// `/` → `_index.md`.
fn url_to_content_path(url: &str) -> PathBuf {
    let trimmed = url.trim_matches('/');
    if trimmed.is_empty() {
        return PathBuf::from("_index.md");
    }
    let segments: Vec<&str> = trimmed.split('/').collect();
    if segments.len() == 1 {
        PathBuf::from(segments[0]).join("_index.md")
    } else {
        let mut path = PathBuf::new();
        for segment in &segments[..segments.len() - 1] {
            path.push(segment);
        }
        path.push(format!("{}.md", segments[segments.len() - 1]));
        path
    }
}

/// ---------------------------------------------------------------------------
/// 5. Realistic fixture (data.gramps encoding)
/// ---------------------------------------------------------------------------
///
/// Materialize `tests/fixtures/realistic.gramps` into `dir`:
///
/// * copy `photos/harry_meowser.jpg` next to it, so the fixture's
///   relative media path resolves exactly like the checked-in file's;
/// * create a real absolute media file and substitute the `@ABS_MEDIA@`
///   placeholder (a checked-in XML file cannot point at a runtime temp
///   file, so the absolute-copy assertion stays hermetic).
///
/// Returns the materialized fixture path.
fn materialize_realistic_fixture(dir: &Path) -> PathBuf {
    // Relative media path: resolved against the fixture's own directory.
    let photos = dir.join("photos");
    fs::create_dir_all(&photos).unwrap();
    fs::copy(
        "tests/fixtures/photos/harry_meowser.jpg",
        photos.join("harry_meowser.jpg"),
    )
    .unwrap();

    // Absolute media path: the @ABS_MEDIA@ placeholder target.
    let abs_photo = dir.join("luna_furball.png");
    fs::write(&abs_photo, b"PNG").unwrap();

    let xml = fs::read_to_string("tests/fixtures/realistic.gramps").unwrap();
    assert!(
        xml.contains("@ABS_MEDIA@"),
        "realistic.gramps must carry the @ABS_MEDIA@ placeholder"
    );
    let materialized = xml.replace("@ABS_MEDIA@", &abs_photo.display().to_string());
    let path = dir.join("realistic.gramps");
    fs::write(&path, materialized).unwrap();
    path
}

/// The realistic fixture must surface the full dataset: Birth-Name
/// display fallback + labelled names, attribute-form place/note types,
/// chronological event index, event roles, family navigation, child
/// relationship types, images (portrait + media pages) and the absolute
/// media copy — every Phase 2 parser/display fix at once.
#[test]
fn realistic_fixture_surfaces_full_dataset() {
    let tmp = tempfile::tempdir().unwrap();
    let fixture = materialize_realistic_fixture(tmp.path());

    let site = tmp.path().join("site");
    let output = binary().arg(&fixture).arg(&site).output().unwrap();
    assert!(
        output.status.success(),
        "pipeline failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    // --- Person: Birth-Name preference, name fallback, labelled names,
    // portrait, life events with roles, family navigation ---
    let person = frontmatter(&site.join("content/people/i0000.md"));
    assert_eq!(person["title"].as_str(), Some("Harry Meowser"));
    assert_eq!(person["template"].as_str(), Some("person.html"));
    assert_eq!(person["extra"]["gramps_id"].as_str(), Some("I0000"));
    assert_eq!(
        person["extra"]["portrait"].as_str(),
        Some("/media/harry_meowser.jpg")
    );

    let props = &person["extra"]["properties"];
    assert_eq!(props["Gender"].as_str(), Some("Male"));
    assert_eq!(props["Birth"].as_str(), Some("2000-03, Whiskerton"));
    assert_eq!(
        props["Names"].as_str(),
        Some("Birth Name: Harry (Haz) Meowser Jr.; Married Name: Harry Furball")
    );

    let events = person["extra"]["events"].as_array().unwrap();
    assert_eq!(events.len(), 2, "birth + marriage events expected");
    assert_eq!(events[0]["type"].as_str(), Some("Birth"));
    assert_eq!(events[0]["date"].as_str(), Some("2000-03"));
    assert_eq!(events[0]["place"].as_str(), Some("Whiskerton"));
    assert_eq!(events[0]["role"].as_str(), Some("Primary"));
    assert_eq!(events[0]["url"].as_str(), Some("/events/e0003/"));
    assert_eq!(events[1]["type"].as_str(), Some("Marriage"));
    assert_eq!(events[1]["role"].as_str(), Some("Primary"));

    let family = &person["extra"]["family"];
    let parents = family["parents"].as_array().unwrap();
    assert_eq!(parents.len(), 2, "father + mother");
    assert_eq!(parents[0]["label"].as_str(), Some("Tom Meowser"));
    assert_eq!(parents[1]["label"].as_str(), Some("Jane Meowser"));
    assert!(
        family.get("siblings").is_none(),
        "Harry is an only child; siblings must be omitted"
    );
    let partners = family["partners"].as_array().unwrap();
    assert_eq!(partners.len(), 1);
    assert_eq!(partners[0]["label"].as_str(), Some("Luna Furball"));
    let children = family["children"].as_array().unwrap();
    assert_eq!(children.len(), 1);
    assert_eq!(children[0]["label"].as_str(), Some("Kitty Meowser"));
    assert_eq!(children[0]["url"].as_str(), Some("/people/i0004/"));

    // The people index renders the fallback display name, never blank.
    let people_index = fs::read_to_string(site.join("content/people/_index.md")).unwrap();
    assert!(people_index.contains("- [Harry Meowser (I0000)](/people/i0000/)"));

    // Links / referenced-by labels are elaborated site-wide (Step 2):
    // families join both parents, events name their participants.
    let links = &person["extra"]["links"];
    let families = links["families"].as_array().unwrap();
    assert_eq!(
        families[0]["label"].as_str(),
        Some("Tom Meowser & Jane Meowser (F0000)")
    );
    assert_eq!(
        families[1]["label"].as_str(),
        Some("Harry Meowser & Luna Furball (F0001)")
    );
    let events = links["events"].as_array().unwrap();
    assert_eq!(
        events[0]["label"].as_str(),
        Some("Birth of Harry Meowser (E0003)")
    );
    assert_eq!(
        events[1]["label"].as_str(),
        Some("Marriage of Harry Meowser & 1 other (E0004)")
    );

    // Event page: place link and participant are named.
    let e0003 = frontmatter(&site.join("content/events/e0003.md"));
    let links = &e0003["extra"]["links"];
    let places = links["places"].as_array().unwrap();
    assert_eq!(places[0]["label"].as_str(), Some("Whiskerton (P0000)"));
    let referenced_by = &e0003["extra"]["referenced_by"];
    let people = referenced_by["people"].as_array().unwrap();
    assert_eq!(people[0]["label"].as_str(), Some("Harry Meowser (I0000)"));

    // Note pages: incoming labels carry descriptions.
    let n0000 = frontmatter(&site.join("content/notes/n0000.md"));
    let referenced_by = &n0000["extra"]["referenced_by"];
    let people = referenced_by["people"].as_array().unwrap();
    assert_eq!(people[0]["label"].as_str(), Some("Harry Meowser (I0000)"));
    let n0001 = frontmatter(&site.join("content/notes/n0001.md"));
    let referenced_by = &n0001["extra"]["referenced_by"];
    let families = referenced_by["families"].as_array().unwrap();
    assert_eq!(
        families[0]["label"].as_str(),
        Some("Tom Meowser & Jane Meowser (F0000)")
    );

    // --- Family pages: titles name both parents; properties carry names;
    // child relationship text ---
    let f0000 = frontmatter(&site.join("content/families/f0000.md"));
    assert_eq!(f0000["title"].as_str(), Some("Tom Meowser & Jane Meowser"));
    let props = &f0000["extra"]["properties"];
    assert_eq!(props["Father"].as_str(), Some("Tom Meowser (I0001)"));
    assert_eq!(props["Mother"].as_str(), Some("Jane Meowser (I0002)"));
    let children = f0000["extra"]["children"].as_array().unwrap();
    assert_eq!(children.len(), 1);
    assert_eq!(
        children[0]["rel"].as_str(),
        Some("father: Birth, mother: Adopted"),
        "differing father/mother relations must join both"
    );
    let f0001 = frontmatter(&site.join("content/families/f0001.md"));
    assert_eq!(
        f0001["title"].as_str(),
        Some("Harry Meowser & Luna Furball")
    );
    let children = f0001["extra"]["children"].as_array().unwrap();
    assert_eq!(
        children[0]["rel"].as_str(),
        Some("Birth"),
        "equal father/mother relations render once"
    );
    let families_index = fs::read_to_string(site.join("content/families/_index.md")).unwrap();
    assert!(families_index.contains("- [Tom Meowser & Jane Meowser (F0000)](/families/f0000/)\n"));
    assert!(
        families_index.contains("- [Harry Meowser & Luna Furball (F0001)](/families/f0001/)\n")
    );

    // --- Places: attribute-form pname and placeobj type ---
    let p0000 = frontmatter(&site.join("content/places/p0000.md"));
    assert_eq!(p0000["title"].as_str(), Some("Whiskerton"));
    assert_eq!(
        p0000["extra"]["properties"]["Name"].as_str(),
        Some("Whiskerton")
    );
    assert_eq!(
        p0000["extra"]["properties"]["Place type"].as_str(),
        Some("Village")
    );
    let p0001 = frontmatter(&site.join("content/places/p0001.md"));
    assert_eq!(p0001["title"].as_str(), Some("England"));
    assert_eq!(
        p0001["extra"]["properties"]["Place type"].as_str(),
        Some("Country")
    );

    // --- Notes: attribute-form and text-form types, preview index lines ---
    let n0000 = frontmatter(&site.join("content/notes/n0000.md"));
    assert_eq!(
        n0000["extra"]["properties"]["Note type"].as_str(),
        Some("Person Note")
    );
    let n0001 = frontmatter(&site.join("content/notes/n0001.md"));
    assert_eq!(
        n0001["extra"]["properties"]["Note type"].as_str(),
        Some("General")
    );
    let notes_index = fs::read_to_string(site.join("content/notes/_index.md")).unwrap();
    assert!(notes_index.contains("- [Biography of Harry Meowser. (N0000)](/notes/n0000/)"));
    assert!(
        notes_index.contains("- [Household notes for the Meowser family. (N0001)](/notes/n0001/)")
    );

    // --- Events: chronological index (year from full ISO, partial and
    // free-text dates) ---
    let events_index = fs::read_to_string(site.join("content/events/_index.md")).unwrap();
    let lines: Vec<&str> = events_index
        .split_once("\n+++\n")
        .unwrap()
        .1
        .lines()
        .collect();
    assert_eq!(lines.len(), 7, "one line per fixture event");
    assert_eq!(lines[0], "- [Birth of Tom Meowser (E0000)](/events/e0000/)");
    assert_eq!(
        lines[1],
        "- [Birth of Luna Furball (E0001)](/events/e0001/)"
    );
    assert_eq!(
        lines[2],
        "- [Marriage of Tom Meowser & Jane Meowser (E0002)](/events/e0002/)"
    );
    // Partial (2000-03) and free-text (about 1980) years sort correctly.
    assert_eq!(
        lines[3],
        "- [Birth of Harry Meowser (E0003)](/events/e0003/)"
    );
    assert_eq!(lines[4], "- [Death of Tom Meowser (E0005)](/events/e0005/)");
    // Harry is Primary, Luna Witness: only the Primary is named, with a
    // `& N other(s)` tail for the non-Primary participant.
    assert_eq!(
        lines[5],
        "- [Marriage of Harry Meowser & 1 other (E0004)](/events/e0004/)"
    );
    assert_eq!(
        lines[6],
        "- [Birth of Kitty Meowser (E0006)](/events/e0006/)"
    );

    // The event page shows the raw date, not a fabricated full date, and
    // the title names the participants (same text as the link label minus
    // the ID suffix).
    let e0003 = frontmatter(&site.join("content/events/e0003.md"));
    assert_eq!(e0003["title"].as_str(), Some("Birth of Harry Meowser"));
    assert_eq!(
        e0003["extra"]["properties"]["Date"].as_str(),
        Some("2000-03")
    );
    let e0004 = frontmatter(&site.join("content/events/e0004.md"));
    assert_eq!(
        e0004["title"].as_str(),
        Some("Marriage of Harry Meowser & 1 other")
    );

    // --- Media: image URLs only for files that actually get copied ---
    let m0000 = frontmatter(&site.join("content/media/m0000.md"));
    assert_eq!(
        m0000["extra"]["image"].as_str(),
        Some("/media/harry_meowser.jpg")
    );
    let m0001 = frontmatter(&site.join("content/media/m0001.md"));
    assert_eq!(
        m0001["extra"]["image"].as_str(),
        Some("/media/luna_furball.png"),
        "absolute media must be copied and rendered"
    );
    let copied = fs::read(site.join("static/media/luna_furball.png")).unwrap();
    assert_eq!(copied, b"PNG", "absolute media must reach static/media/");
    assert!(site.join("static/media/harry_meowser.jpg").is_file());

    // --- Timeline: chronological, people resolved to display names ---
    let timeline = fs::read_to_string(site.join("content/timeline/_index.md")).unwrap();
    let lines: Vec<&str> = timeline.split_once("\n+++\n").unwrap().1.lines().collect();
    assert_eq!(lines.len(), 7, "one timeline bullet per fixture event");
    assert_eq!(
        lines[0],
        "- **1975-03-10** Birth — Whiskerton: Tom Meowser (Primary)"
    );
    assert_eq!(
        lines[1],
        "- **about 1980** Birth — England: Luna Furball (Primary)"
    );
    assert_eq!(
        lines[2],
        "- **1999-06-12** Marriage — England: Tom Meowser (Family), Jane Meowser (Family)"
    );
    assert_eq!(
        lines[3],
        "- **2000-03** Birth — Whiskerton: Harry Meowser (Primary)"
    );
    assert_eq!(
        lines[5],
        "- **2021-08-15** Marriage — England: Harry Meowser (Primary), Luna Furball (Witness)"
    );
    assert_eq!(
        lines[6],
        "- **2022-05-01** Birth — Whiskerton: Kitty Meowser (Primary)"
    );

    // --- Search index enabled ---
    let config: toml::Value =
        toml::from_str(&fs::read_to_string(site.join("zola.toml")).unwrap()).unwrap();
    assert_eq!(config["build_search_index"].as_bool(), Some(true));
}

/// The realistic fixture's generated site must build with the real `zola`
/// binary (gated on availability, like `generated_site_builds_with_zola`).
#[test]
fn realistic_site_builds_with_zola() {
    if !zola_available() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let fixture = materialize_realistic_fixture(tmp.path());
    let site = tmp.path().join("site");
    let output = binary().arg(&fixture).arg(&site).output().unwrap();
    assert!(
        output.status.success(),
        "pipeline failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let build = Command::new("zola")
        .arg("build")
        .current_dir(&site)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "zola build failed: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    // The rendered person page carries the Birth-Name title and portrait.
    let person_html = fs::read_to_string(site.join("public/people/i0000/index.html")).unwrap();
    assert!(person_html.contains("Harry Meowser"));
    assert!(person_html.contains("/media/harry_meowser.jpg"));
    // The linked note renders on its own page with the attribute-form type.
    let note_html = fs::read_to_string(site.join("public/notes/n0000/index.html")).unwrap();
    assert!(note_html.contains("Biography of Harry Meowser."));
    assert!(note_html.contains("Person Note"));
}
