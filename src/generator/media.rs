//! Media object page generation: section index + item pages.

use crate::error::Error;
use crate::generator::label::{link_label, media_description};
use crate::generator::{Generator, links_table, properties_table};
use crate::model::{MediaObject, ObjectRef};
use crate::zola_init::{is_image_mime, media_copy_target};

/// Sort key for the media index: gramps ID (case-insensitive).
fn sort_key(media: &MediaObject) -> String {
    media.gramps_id.to_lowercase()
}

/// Build the `[extra]` TOML table for one media page.
fn media_extra(g: &Generator, media_index: usize, media: &MediaObject) -> toml::Value {
    let obj_ref = ObjectRef::media(media_index);

    let mut props: Vec<(&str, String)> = Vec::new();

    if let Some(mime) = &media.mime
        && !mime.is_empty()
    {
        props.push(("MIME type", mime.clone()));
    }
    if let Some(desc) = &media.description
        && !desc.is_empty()
    {
        props.push(("Description", desc.clone()));
    }

    let prop_pairs: Vec<(&str, &str)> = props
        .iter()
        .map(|(key, value)| (*key, value.as_str()))
        .collect();

    let mut extra = toml::map::Map::new();
    extra.insert(
        "gramps_id".into(),
        toml::Value::String(media.gramps_id.clone()),
    );
    extra.insert("properties".into(), properties_table(&prop_pairs));
    extra.insert(
        "links".into(),
        links_table(g.db, g.idx, g.idx.forward_links(obj_ref)),
    );
    extra.insert(
        "referenced_by".into(),
        links_table(g.db, g.idx, g.idx.reverse_links(obj_ref)),
    );
    // When the MIME type is an image *and* the file will actually be
    // copied to `static/media/`, the page renders it inline as an `<img>`;
    // other media (or an absent MIME) keep the link-only behavior.
    if let Some(mime) = &media.mime
        && is_image_mime(mime)
        && let Some(url) = g
            .source_file
            .and_then(|source_file| media_copy_target(source_file, g.output_dir, &media.path))
            .map(|copied| copied.url())
    {
        extra.insert("image".into(), toml::Value::String(url));
    }
    toml::Value::Table(extra)
}

/// Generate `content/media/_index.md` (sorted link list) and one page per
/// media object.
pub fn generate(g: &Generator) -> Result<(), Error> {
    let mut sorted: Vec<(usize, &MediaObject)> = g.db.media_objects.iter().enumerate().collect();
    sorted.sort_by(|a, b| sort_key(a.1).cmp(&sort_key(b.1)));

    let mut index_body = String::new();
    for (index, media) in &sorted {
        let slug = g.slug(&media.gramps_id);
        let index_label = link_label(g.db, g.idx, ObjectRef::media(*index));
        index_body.push_str(&format!(
            "- [{label}](/media/{slug}/)\n",
            label = index_label
        ));
        // Title: description → file name (last path segment) → bare ID. The
        // Step 6 template guard drops the chip when the title is the ID; an
        // object with neither description nor path renders `M0000`.
        let description = media_description(media);
        let title = if description.is_empty() {
            media.gramps_id.clone()
        } else {
            description
        };
        let extra = media_extra(g, *index, media);
        let path = g
            .output_dir
            .join("content")
            .join("media")
            .join(format!("{slug}.md"));
        g.write_page(&path, &title, "media.html", Some(extra), "")?;
    }

    let index_path = g.output_dir.join("content").join("media").join("_index.md");
    g.write_page(&index_path, "Media", "section.html", None, &index_body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generator::Generator;
    use crate::model::{GrampsDatabase, MediaObject, Note};

    /// A small database with media objects, one linked to a note.
    fn sample_db() -> GrampsDatabase {
        let mut db = GrampsDatabase::new();

        db.notes.push(Note {
            handle: "n1".into(),
            gramps_id: "N0000".into(),
            note_type: "General".into(),
            text: "Media note.".into(),
        });

        // Media 0: with description and mime, linked to a note.
        db.media_objects.push(MediaObject {
            handle: "m1".into(),
            gramps_id: "M0001".into(),
            path: "photos/harry.jpg".into(),
            mime: Some("image/jpeg".into()),
            description: Some("Portrait of Harry".into()),
            note_refs: vec!["n1".into()],
        });
        // Media 1: minimal — no mime, no description.
        db.media_objects.push(MediaObject {
            handle: "m2".into(),
            gramps_id: "M0000".into(),
            path: "scan.pdf".into(),
            mime: None,
            description: None,
            note_refs: vec![],
        });

        db
    }

    fn frontmatter_of(g: &Generator, relative: &str) -> toml::Value {
        crate::generator::parse_frontmatter(&g.output_dir.join(relative)).unwrap()
    }

    #[test]
    fn media_index_sorted_by_gramps_id() {
        let db = sample_db();
        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        let raw = std::fs::read_to_string(tmp.path().join("content/media/_index.md")).unwrap();
        let markdown = raw.split_once("\n+++\n").unwrap().1;
        let lines: Vec<&str> = markdown.lines().collect();

        // M0000 sorts before M0001 by gramps_id; M0000 has no description so
        // the index label falls back to the file name (last path segment):
        // `scan.pdf (M0000)`, never the bare ID.
        assert_eq!(lines[0], "- [scan.pdf (M0000)](/media/m0000/)");
        assert_eq!(lines[1], "- [Portrait of Harry (M0001)](/media/m0001/)");
    }

    #[test]
    fn media_page_has_expected_frontmatter() {
        let db = sample_db();
        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        let front = frontmatter_of(&g, "content/media/m0001.md");
        assert_eq!(front["title"].as_str(), Some("Portrait of Harry"));
        assert_eq!(front["template"].as_str(), Some("media.html"));
        assert_eq!(front["extra"]["gramps_id"].as_str(), Some("M0001"));
        assert_eq!(
            front["extra"]["properties"]["MIME type"].as_str(),
            Some("image/jpeg")
        );
        assert_eq!(
            front["extra"]["properties"]["Description"].as_str(),
            Some("Portrait of Harry")
        );

        // Outgoing links: the linked note.
        let links = front["extra"]["links"].as_table().unwrap();
        let notes = links["notes"].as_array().unwrap();
        assert_eq!(notes[0]["label"].as_str(), Some("Media note. (N0000)"));
    }

    #[test]
    fn media_without_mime_or_description_uses_file_name_title() {
        let db = sample_db();
        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        let front = frontmatter_of(&g, "content/media/m0000.md");
        assert_eq!(front["title"].as_str(), Some("scan.pdf"));
        assert_eq!(front["template"].as_str(), Some("media.html"));
        let props = front["extra"]["properties"].as_table().unwrap();
        assert!(props.is_empty(), "minimal media object has no properties");
    }

    #[test]
    fn media_with_neither_description_nor_path_uses_bare_id() {
        let mut db = GrampsDatabase::new();
        db.media_objects.push(MediaObject {
            handle: "m1".into(),
            gramps_id: "M0000".into(),
            path: "".into(),
            mime: None,
            description: None,
            note_refs: vec![],
        });

        let (idx, _) = crate::index::build_index(&db);
        let tmp = tempfile::tempdir().unwrap();
        let g = Generator::new(&db, &idx, tmp.path());

        generate(&g).unwrap();

        let front = frontmatter_of(&g, "content/media/m0000.md");
        assert_eq!(front["title"].as_str(), Some("M0000"));

        let raw = std::fs::read_to_string(tmp.path().join("content/media/_index.md")).unwrap();
        let markdown = raw.split_once("\n+++\n").unwrap().1;
        // Empty description + empty path: the index line dedupes to the
        // bare ID — never `M0000 (M0000)`.
        assert_eq!(markdown, "- [M0000](/media/m0000/)\n");
    }

    #[test]
    fn media_page_sets_image_url_for_image_mime() {
        let tmp = tempfile::tempdir().unwrap();
        // A real file under the source dir, so the copy decision succeeds.
        let src_dir = tmp.path().join("source");
        std::fs::create_dir_all(src_dir.join("photos")).unwrap();
        std::fs::write(src_dir.join("photos").join("red_cat.png"), b"png").unwrap();
        let source_file = src_dir.join("family.gramps");

        let mut db = GrampsDatabase::new();
        db.media_objects.push(MediaObject {
            handle: "m1".into(),
            gramps_id: "M0000".into(),
            path: "photos/red_cat.png".into(),
            mime: Some("image/png".into()),
            description: Some("A red cat".into()),
            note_refs: vec![],
        });
        let (idx, _) = crate::index::build_index(&db);
        let out = tmp.path().join("site");
        let g = Generator::new(&db, &idx, &out).with_source_file(&source_file);

        generate(&g).unwrap();

        let front = frontmatter_of(&g, "content/media/m0000.md");
        assert_eq!(
            front["extra"]["image"].as_str(),
            Some("/media/red_cat.png"),
            "an image mime whose file is copied renders an inline image URL"
        );
    }

    #[test]
    fn media_page_omits_image_url_for_non_image() {
        let tmp = tempfile::tempdir().unwrap();
        // The PDF file exists on disk, so the copy decision would succeed —
        // but a non-image mime must never render as an image.
        let src_dir = tmp.path().join("source");
        std::fs::create_dir_all(&src_dir).unwrap();
        std::fs::write(src_dir.join("scan.pdf"), b"pdf").unwrap();
        let source_file = src_dir.join("family.gramps");

        let mut db = GrampsDatabase::new();
        db.media_objects.push(MediaObject {
            handle: "m1".into(),
            gramps_id: "M0000".into(),
            path: "scan.pdf".into(),
            mime: Some("application/pdf".into()),
            description: None,
            note_refs: vec![],
        });
        let (idx, _) = crate::index::build_index(&db);
        let out = tmp.path().join("site");
        let g = Generator::new(&db, &idx, &out).with_source_file(&source_file);

        generate(&g).unwrap();

        let front = frontmatter_of(&g, "content/media/m0000.md");
        let extra = front["extra"].as_table().unwrap();
        assert!(
            !extra.contains_key("image"),
            "a non-image mime (even with a copyable file) emits no image URL"
        );
    }
}
