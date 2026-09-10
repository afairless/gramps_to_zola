//! Zola project scaffolding and media copying.
//!
//! Output-stage setup in two phases: first run `zola init --force` in the
//! output directory to produce the canonical Zola skeleton (directory
//! layout and `zola.toml` from the installed Zola version), then overlay
//! our custom `zola.toml` (with generator provenance), the embedded
//! templates from `crate::templates`, and the 8 content category
//! directories. Media files referenced by the database are copied into
//! `static/media/`.

use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

use log::{debug, info, warn};

use crate::error::Error;
use crate::model::{GrampsDatabase, MediaObject, ParseMetadata};
use crate::templates;

/// The 8 content categories, in display order.
const CATEGORIES: [&str; 8] = [
    "people",
    "families",
    "events",
    "places",
    "sources",
    "media",
    "repositories",
    "notes",
];

/// Create a complete, self-contained Zola project under `output_dir`.
///
/// Errors with [`Error::OutputDirExists`] when `output_dir` already
/// contains files and `force` is false. With `force`, generated files are
/// overwritten in place; nothing outside `output_dir` is ever deleted.
pub fn scaffold(
    output_dir: &Path,
    title: &str,
    metadata: &ParseMetadata,
    force: bool,
) -> Result<(), Error> {
    if output_dir.exists() && !is_dir_empty(output_dir)? && !force {
        return Err(Error::OutputDirExists {
            path: output_dir.display().to_string(),
        });
    }

    // Ensure output dir exists (zola init needs a dir to cd into).
    fs::create_dir_all(output_dir)?;

    // Run `zola init --force` in the output directory, piping 10 newlines
    // to answer the interactive prompts (URL, Sass compilation, search
    // index, and any future prompts — extra newlines are harmless).
    let mut child = Command::new("zola")
        .args(["init", "--force"])
        .current_dir(output_dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                Error::ZolaBinaryNotFound
            } else {
                Error::Io(e)
            }
        })?;

    // Write 10 newlines to answer prompts.
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(b"\n\n\n\n\n\n\n\n\n\n")?;
    }
    // stdin is dropped here, closing the pipe.

    let init_output = child.wait_with_output()?;
    if !init_output.status.success() {
        let stderr = String::from_utf8_lossy(&init_output.stderr);
        return Err(Error::Other(format!("zola init failed: {}", stderr.trim())));
    }

    // Verify that `zola init` produced a `zola.toml` (Zola >= 0.23).
    // Older Zola versions produce `config.toml` instead, which would
    // leave the site with two config files.
    ensure_zola_toml_present(output_dir)?;

    // Remove stale config.toml from older versions of this tool.
    let config_toml = output_dir.join("config.toml");
    if config_toml.exists() {
        fs::remove_file(&config_toml)?;
    }

    // Overwrite zola.toml with our custom config.
    fs::write(
        output_dir.join("zola.toml"),
        render_config(title, metadata)?,
    )?;

    // Write embedded templates.
    for (name, content) in templates::TEMPLATES {
        fs::write(output_dir.join("templates").join(name), content)?;
    }

    // Create content category directories.
    for category in CATEGORIES {
        fs::create_dir_all(output_dir.join("content").join(category))?;
    }

    info!(
        "Scaffolded Zola project at {} ({} templates, {} content categories)",
        output_dir.display(),
        templates::TEMPLATES.len(),
        CATEGORIES.len()
    );
    Ok(())
}

/// True when `dir` exists and contains no entries.
fn is_dir_empty(dir: &Path) -> Result<bool, Error> {
    Ok(fs::read_dir(dir)?.next().is_none())
}

/// Verify that `zola init` produced a `zola.toml` (Zola >= 0.23).
///
/// Older Zola versions produce `config.toml` instead, which would leave
/// the site with two config files. Returned as an error so the user knows
/// to upgrade Zola.
fn ensure_zola_toml_present(output_dir: &Path) -> Result<(), Error> {
    if output_dir.join("zola.toml").exists() {
        return Ok(());
    }
    Err(Error::Other(
        "zola init did not produce zola.toml — Zola >= 0.23 required".into(),
    ))
}

/// Serialize the site `zola.toml`, embedding generator provenance in
/// `[extra.generator]` for the home page template.
fn render_config(title: &str, metadata: &ParseMetadata) -> Result<String, Error> {
    let mut root = toml::map::Map::new();
    // "/" is a valid local URL, so the generated site serves and builds
    // out of the box. Users deploying under a subpath must set the real
    // URL (e.g. https://user.github.io/repo/) in zola.toml themselves.
    root.insert("base_url".into(), toml::Value::String("/".into()));
    root.insert("title".into(), toml::Value::String(title.to_string()));
    root.insert("compile_sass".into(), toml::Value::Boolean(false));
    root.insert("build_search_index".into(), toml::Value::Boolean(false));

    let mut counts = toml::map::Map::new();
    counts.insert(
        "people".into(),
        toml::Value::Integer(metadata.counts.people as i64),
    );
    counts.insert(
        "families".into(),
        toml::Value::Integer(metadata.counts.families as i64),
    );
    counts.insert(
        "events".into(),
        toml::Value::Integer(metadata.counts.events as i64),
    );
    counts.insert(
        "places".into(),
        toml::Value::Integer(metadata.counts.places as i64),
    );
    counts.insert(
        "sources".into(),
        toml::Value::Integer(metadata.counts.sources as i64),
    );
    counts.insert(
        "media".into(),
        toml::Value::Integer(metadata.counts.media as i64),
    );
    counts.insert(
        "repositories".into(),
        toml::Value::Integer(metadata.counts.repositories as i64),
    );
    counts.insert(
        "notes".into(),
        toml::Value::Integer(metadata.counts.notes as i64),
    );

    let mut generator = toml::map::Map::new();
    generator.insert("tool".into(), toml::Value::String("gramps_to_zola".into()));
    generator.insert(
        "version".into(),
        toml::Value::String(env!("CARGO_PKG_VERSION").into()),
    );
    generator.insert(
        "parsed_at".into(),
        toml::Value::String(
            metadata
                .parsed_at
                .to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        ),
    );
    generator.insert(
        "source_file".into(),
        toml::Value::String(source_file_name(metadata)),
    );
    generator.insert(
        "gramps_xml_version".into(),
        toml::Value::String(metadata.gramps_xml_version.clone().unwrap_or_default()),
    );
    generator.insert("counts".into(), toml::Value::Table(counts));

    let mut extra = toml::map::Map::new();
    extra.insert("generator".into(), toml::Value::Table(generator));
    root.insert("extra".into(), toml::Value::Table(extra));

    toml::to_string(&toml::Value::Table(root))
        .map_err(|e| Error::Other(format!("failed to serialize zola.toml: {e}")))
}

/// The input file's basename for provenance display.
fn source_file_name(metadata: &ParseMetadata) -> String {
    metadata
        .source_path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| metadata.source_path.display().to_string())
}

/// Copy every media file referenced by the database into
/// `static/media/` under `output_dir`.
///
/// Relative `src` paths are project-relative: they resolve against the
/// directory containing `source_file` and must stay inside it (`..`
/// components and canonical escapes outside the source directory are
/// rejected). Absolute `src` paths are an explicit, user-declared location
/// outside the source tree — real Gramps exports record media this way —
/// and are copied when the file exists and is readable. Paths that resolve
/// to a directory, into the site's own `static/media/`, or that do not
/// exist are skipped with a warning and never halt generation.
pub fn copy_media(db: &GrampsDatabase, source_file: &Path, output_dir: &Path) -> Result<(), Error> {
    let source_dir = match source_file.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let source_canonical = fs::canonicalize(&source_dir)?;
    let target_dir = output_dir.join("static").join("media");
    fs::create_dir_all(&target_dir)?;
    // Canonicalize so the self-copy guard in `copy_one_media` also matches
    // when the output directory is reached through a symlink (e.g. /tmp on
    // macOS).
    let target_dir = fs::canonicalize(&target_dir)?;

    let mut used_names: HashSet<String> = HashSet::new();
    for media in &db.media_objects {
        let Some(target) = copy_one_media(media, &source_dir, &source_canonical, &target_dir)?
        else {
            continue;
        };
        let name = target
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if !used_names.insert(name.clone()) {
            warn!("Multiple media objects copy to '{name}'; later file overwrites earlier");
        }
        debug!(
            "Copied media {} ({}) to {}",
            media.gramps_id,
            media.path,
            target.display()
        );
    }
    Ok(())
}

/// Copy one media file. Returns the target path on success, `None` when the
/// source is skipped (already warned about).
///
/// The path policy is deliberately asymmetric:
///
/// - **Relative paths are project-relative and stay sandboxed:** they
///   resolve against `source_dir`, `..` components are rejected, and the
///   canonical target must remain inside `source_canonical`.
/// - **Absolute paths are an explicit, user-declared location outside the
///   source tree** (real Gramps exports write them); the file is copied
///   when it exists and is readable.
///
/// Both branches are subject to the shared checks below: directories, and
/// (absolute or relative) paths resolving into the site's own
/// `static/media/` directory (the self-copy guard), are skipped.
fn copy_one_media(
    media: &MediaObject,
    source_dir: &Path,
    source_canonical: &Path,
    target_dir: &Path,
) -> Result<Option<PathBuf>, Error> {
    let rel = Path::new(&media.path);
    if rel.as_os_str().is_empty() {
        warn!("Media {} has an empty path; skipping", media.gramps_id);
        return Ok(None);
    }

    // Resolve the source. Absolute paths bypass the source-dir sandbox;
    // relative paths resolve against `source_dir` and must stay inside it.
    let canonical = if rel.is_absolute() {
        match fs::canonicalize(rel) {
            Ok(canonical) => canonical,
            Err(_) => {
                warn!(
                    "Media {} source file '{}' not found; skipping",
                    media.gramps_id, media.path
                );
                return Ok(None);
            }
        }
    } else {
        if rel.components().any(|c| matches!(c, Component::ParentDir)) {
            warn!(
                "Media {} path '{}' contains '..'; skipping (path traversal guard)",
                media.gramps_id, media.path
            );
            return Ok(None);
        }
        let resolved = source_dir.join(rel);
        let canonical = match fs::canonicalize(&resolved) {
            Ok(canonical) => canonical,
            Err(_) => {
                warn!(
                    "Media {} source file '{}' not found; skipping",
                    media.gramps_id,
                    resolved.display()
                );
                return Ok(None);
            }
        };
        if !canonical.starts_with(source_canonical) {
            warn!(
                "Media {} path '{}' resolves outside the source directory; skipping",
                media.gramps_id, media.path
            );
            return Ok(None);
        }
        canonical
    };

    if canonical.is_dir() {
        warn!(
            "Media {} path '{}' resolves to a directory; skipping",
            media.gramps_id, media.path
        );
        return Ok(None);
    }
    if canonical.starts_with(target_dir) {
        warn!(
            "Media {} path '{}' resolves inside the output media directory; skipping (self-copy guard)",
            media.gramps_id, media.path
        );
        return Ok(None);
    }

    let file_name = canonical.file_name().ok_or_else(|| {
        Error::Other(format!(
            "resolved media path '{}' has no file name",
            canonical.display()
        ))
    })?;
    let target = target_dir.join(file_name);
    fs::copy(&canonical, &target)?;
    Ok(Some(target))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ObjectCounts;
    use std::fs;

    /// Return `true` if the `zola` binary is available on `$PATH`.
    ///
    /// Used by scaffold tests to skip gracefully when the binary is
    /// absent — ensures `cargo test` passes everywhere even though the
    /// revised scaffold function depends on `zola init`.
    fn zola_available() -> bool {
        std::process::Command::new("zola")
            .arg("--version")
            .output()
            .is_ok()
    }

    #[test]
    fn zola_available_matches_system_probe() {
        let probe = std::process::Command::new("zola")
            .arg("--version")
            .output()
            .is_ok();
        assert_eq!(zola_available(), probe);
    }

    /// Deterministic parse metadata for scaffold tests.
    fn sample_metadata(source: &Path) -> ParseMetadata {
        ParseMetadata {
            source_path: source.to_path_buf(),
            parsed_at: chrono::DateTime::parse_from_rfc3339("2025-01-01T12:00:00Z")
                .unwrap()
                .with_timezone(&chrono::Utc),
            gramps_xml_version: Some("1.7.1".into()),
            counts: ObjectCounts {
                people: 1,
                families: 1,
                events: 1,
                places: 1,
                sources: 1,
                media: 1,
                repositories: 1,
                notes: 1,
            },
        }
    }

    #[test]
    fn scaffold_creates_expected_tree() {
        if !zola_available() {
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let out = tmp.path().join("site");
        let metadata = sample_metadata(Path::new("family.gramps"));

        scaffold(&out, "Family Genealogy", &metadata, false).unwrap();

        assert!(out.join("zola.toml").is_file());
        // Skeleton directories from `zola init`.
        assert!(out.join("sass").is_dir());
        assert!(out.join("themes").is_dir());
        assert!(out.join("static").is_dir());
        assert!(out.join("templates").is_dir());
        // `static/media/` is created by `copy_media()`, not by scaffold.
        for category in CATEGORIES {
            assert!(out.join("content").join(category).is_dir());
        }
        for (name, _) in templates::TEMPLATES {
            assert!(out.join("templates").join(name).is_file());
        }
    }

    #[test]
    fn scaffold_writes_provenance_config() {
        if !zola_available() {
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let out = tmp.path().join("site");
        let metadata = sample_metadata(Path::new("family.gramps"));

        scaffold(&out, "My Family", &metadata, false).unwrap();

        let raw = fs::read_to_string(out.join("zola.toml")).unwrap();
        let config: toml::Value = toml::from_str(&raw).unwrap();
        assert_eq!(config["title"].as_str(), Some("My Family"));
        assert_eq!(config["base_url"].as_str(), Some("/"));
        assert_eq!(config["compile_sass"].as_bool(), Some(false));
        assert_eq!(config["build_search_index"].as_bool(), Some(false));

        let generator = &config["extra"]["generator"];
        assert_eq!(generator["tool"].as_str(), Some("gramps_to_zola"));
        assert_eq!(
            generator["version"].as_str(),
            Some(env!("CARGO_PKG_VERSION"))
        );
        assert_eq!(generator["source_file"].as_str(), Some("family.gramps"));
        assert_eq!(generator["gramps_xml_version"].as_str(), Some("1.7.1"));
        assert_eq!(
            generator["parsed_at"].as_str(),
            Some("2025-01-01T12:00:00Z")
        );
        assert_eq!(generator["counts"]["people"].as_integer(), Some(1));
        assert_eq!(generator["counts"]["media"].as_integer(), Some(1));
    }

    #[test]
    fn scaffold_errors_on_non_empty_dir_without_force() {
        if !zola_available() {
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let out = tmp.path().join("site");
        fs::create_dir(&out).unwrap();
        fs::write(out.join("stale.txt"), "x").unwrap();
        let metadata = sample_metadata(Path::new("family.gramps"));

        let err = scaffold(&out, "T", &metadata, false).unwrap_err();
        assert!(matches!(err, Error::OutputDirExists { .. }));
        // Nothing was written.
        assert!(!out.join("zola.toml").exists());
    }

    #[test]
    fn scaffold_allows_non_empty_dir_with_force() {
        if !zola_available() {
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let out = tmp.path().join("site");
        fs::create_dir(&out).unwrap();
        fs::write(out.join("stale.txt"), "x").unwrap();
        let metadata = sample_metadata(Path::new("family.gramps"));

        scaffold(&out, "T", &metadata, true).unwrap();

        assert!(out.join("zola.toml").is_file());
        // Pre-existing files are overwritten in place, never deleted.
        assert!(out.join("stale.txt").is_file());
    }

    #[test]
    fn scaffold_removes_stale_config_toml() {
        if !zola_available() {
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let out = tmp.path().join("site");
        fs::create_dir(&out).unwrap();
        // A config.toml left over from an older version of the tool.
        fs::write(out.join("config.toml"), "old config").unwrap();
        fs::write(out.join("stale.txt"), "x").unwrap();
        let metadata = sample_metadata(Path::new("family.gramps"));

        scaffold(&out, "T", &metadata, true).unwrap();

        // The stale config.toml is removed so only zola.toml remains.
        assert!(!out.join("config.toml").exists());
        assert!(out.join("zola.toml").is_file());
        // Unrelated pre-existing files still persist.
        assert!(out.join("stale.txt").is_file());
    }

    #[test]
    fn scaffold_detects_old_zola() {
        // Simulate an old Zola (< 0.23) that produced config.toml instead
        // of zola.toml: only config.toml present in the output dir. The
        // version guard must reject the skeleton.
        let tmp = tempfile::tempdir().unwrap();
        let out = tmp.path().join("site");
        fs::create_dir(&out).unwrap();
        fs::write(out.join("config.toml"), "old zola config").unwrap();

        let err = ensure_zola_toml_present(&out).unwrap_err();
        let message = err.to_string();
        assert!(
            message.contains("zola.toml"),
            "unexpected message: {message}"
        );
        assert!(message.contains("0.23"), "unexpected message: {message}");
    }

    /// A database with media objects covering valid, nested, missing,
    /// traversal, absolute (existing and nonexistent), and symlinked paths.
    /// Returns `(db, outside, abs_photo)` — the path outside the source dir
    /// behind the symlink, and an existing absolute file expected to be
    /// copied.
    fn media_db(src_dir: &Path) -> (GrampsDatabase, std::path::PathBuf, std::path::PathBuf) {
        fs::create_dir_all(src_dir.join("sub")).unwrap();
        fs::write(src_dir.join("photo.jpg"), b"jpeg").unwrap();
        fs::write(src_dir.join("sub").join("nested.png"), b"png").unwrap();
        let outside = src_dir.parent().unwrap().join("outside.txt");
        fs::write(&outside, b"secret").unwrap();
        // An existing absolute file outside the source tree (copied under
        // the absolute-path policy).
        let abs_photo = src_dir.parent().unwrap().join("absolute_photo.jpg");
        fs::write(&abs_photo, b"abs").unwrap();
        // A nonexistent absolute path (its directory is never created).
        let absent_abs = src_dir.join("never").join("absent.png");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, src_dir.join("link.jpg")).unwrap();

        let db = GrampsDatabase {
            media_objects: vec![
                MediaObject {
                    handle: "h1".into(),
                    gramps_id: "M0000".into(),
                    path: "photo.jpg".into(),
                    mime: None,
                    description: None,
                    note_refs: vec![],
                },
                MediaObject {
                    handle: "h2".into(),
                    gramps_id: "M0001".into(),
                    path: "sub/nested.png".into(),
                    mime: None,
                    description: None,
                    note_refs: vec![],
                },
                MediaObject {
                    handle: "h3".into(),
                    gramps_id: "M0002".into(),
                    path: "../escape.txt".into(),
                    mime: None,
                    description: None,
                    note_refs: vec![],
                },
                MediaObject {
                    handle: "h4".into(),
                    gramps_id: "M0003".into(),
                    path: absent_abs.display().to_string(),
                    mime: None,
                    description: None,
                    note_refs: vec![],
                },
                MediaObject {
                    handle: "h5".into(),
                    gramps_id: "M0004".into(),
                    path: "missing.jpg".into(),
                    mime: None,
                    description: None,
                    note_refs: vec![],
                },
                MediaObject {
                    handle: "h6".into(),
                    gramps_id: "M0005".into(),
                    path: "link.jpg".into(),
                    mime: None,
                    description: None,
                    note_refs: vec![],
                },
                MediaObject {
                    handle: "h7".into(),
                    gramps_id: "M0006".into(),
                    path: abs_photo.display().to_string(),
                    mime: None,
                    description: None,
                    note_refs: vec![],
                },
            ],
            ..GrampsDatabase::new()
        };
        (db, outside, abs_photo)
    }

    #[test]
    fn copy_media_copies_valid_files_and_skips_unsafe_ones() {
        let tmp = tempfile::tempdir().unwrap();
        let src_dir = tmp.path().join("src");
        let (db, outside, abs_photo) = media_db(&src_dir);

        let out = tmp.path().join("site");
        let source_file = src_dir.join("family.gramps");
        copy_media(&db, &source_file, &out).unwrap();

        let media_dir = out.join("static").join("media");
        assert_eq!(fs::read(media_dir.join("photo.jpg")).unwrap(), b"jpeg");
        assert_eq!(fs::read(media_dir.join("nested.png")).unwrap(), b"png");
        // Existing absolute files are now copied.
        assert_eq!(
            fs::read(media_dir.join("absolute_photo.jpg")).unwrap(),
            b"abs"
        );
        assert!(!media_dir.join("escape.txt").exists());
        assert!(!media_dir.join("absent.png").exists());
        assert!(!media_dir.join("missing.jpg").exists());
        #[cfg(unix)]
        assert!(!media_dir.join("link.jpg").exists());
        // The files outside the source directory stay untouched.
        assert_eq!(fs::read(&outside).unwrap(), b"secret");
        assert_eq!(fs::read(&abs_photo).unwrap(), b"abs");
    }

    #[test]
    fn copy_media_copies_absolute_existing_file() {
        let tmp = tempfile::tempdir().unwrap();
        let src_dir = tmp.path().join("src");
        fs::create_dir_all(&src_dir).unwrap();
        let abs_photo = tmp.path().join("photo.jpg");
        fs::write(&abs_photo, b"abs").unwrap();

        let db = GrampsDatabase {
            media_objects: vec![MediaObject {
                handle: "h1".into(),
                gramps_id: "M0000".into(),
                path: abs_photo.display().to_string(),
                mime: None,
                description: None,
                note_refs: vec![],
            }],
            ..GrampsDatabase::new()
        };

        let out = tmp.path().join("site");
        let source_file = src_dir.join("family.gramps");
        copy_media(&db, &source_file, &out).unwrap();

        assert_eq!(
            fs::read(out.join("static").join("media").join("photo.jpg")).unwrap(),
            b"abs"
        );
    }

    #[test]
    fn copy_media_skips_nonexistent_absolute_path() {
        let tmp = tempfile::tempdir().unwrap();
        let src_dir = tmp.path().join("src");
        fs::create_dir_all(&src_dir).unwrap();
        // An absolute path that is guaranteed not to exist (the
        // intermediate directory is never created).
        let missing = tmp.path().join("no-such-dir").join("photo.png");

        let db = GrampsDatabase {
            media_objects: vec![MediaObject {
                handle: "h1".into(),
                gramps_id: "M0000".into(),
                path: missing.display().to_string(),
                mime: None,
                description: None,
                note_refs: vec![],
            }],
            ..GrampsDatabase::new()
        };

        let out = tmp.path().join("site");
        let source_file = src_dir.join("family.gramps");
        copy_media(&db, &source_file, &out).unwrap();

        // Skipped with a warning: the media directory exists (created by
        // copy_media) but stays empty.
        let media_dir = out.join("static").join("media");
        assert!(media_dir.is_dir());
        assert_eq!(fs::read_dir(&media_dir).unwrap().count(), 0);
    }

    #[test]
    fn copy_media_still_skips_parent_dir_relative() {
        let tmp = tempfile::tempdir().unwrap();
        let src_dir = tmp.path().join("src");
        fs::create_dir_all(&src_dir).unwrap();

        let db = GrampsDatabase {
            media_objects: vec![MediaObject {
                handle: "h1".into(),
                gramps_id: "M0000".into(),
                path: "../escape.txt".into(),
                mime: None,
                description: None,
                note_refs: vec![],
            }],
            ..GrampsDatabase::new()
        };

        let out = tmp.path().join("site");
        let source_file = src_dir.join("family.gramps");
        copy_media(&db, &source_file, &out).unwrap();

        // The traversal guard still rejects relative `..` segments.
        let media_dir = out.join("static").join("media");
        assert!(media_dir.is_dir());
        assert_eq!(fs::read_dir(&media_dir).unwrap().count(), 0);
    }

    #[test]
    fn copy_media_skips_path_inside_output() {
        let tmp = tempfile::tempdir().unwrap();
        let src_dir = tmp.path().join("src");
        fs::create_dir_all(&src_dir).unwrap();
        // A file already sitting in the site's own media directory.
        let out = tmp.path().join("site");
        let media_dir = out.join("static").join("media");
        fs::create_dir_all(&media_dir).unwrap();
        let inside = media_dir.join("already.png");
        fs::write(&inside, b"original").unwrap();

        let db = GrampsDatabase {
            media_objects: vec![MediaObject {
                handle: "h1".into(),
                gramps_id: "M0000".into(),
                path: inside.display().to_string(),
                mime: None,
                description: None,
                note_refs: vec![],
            }],
            ..GrampsDatabase::new()
        };

        let source_file = src_dir.join("family.gramps");
        copy_media(&db, &source_file, &out).unwrap();

        // Self-copy hazard guard: nothing was copied, the original stays.
        assert_eq!(fs::read(&inside).unwrap(), b"original");
        assert_eq!(fs::read_dir(&media_dir).unwrap().count(), 1);
    }
}
