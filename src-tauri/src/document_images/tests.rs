//! Tests for `DIM-document-images.md`.

use base64::Engine as _;

use super::*;
use crate::fs::RootFs;

/// The smallest bytes that read as a PNG, made different by `tag`.
pub(crate) fn png(tag: &str) -> Vec<u8> {
    let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    bytes.extend_from_slice(tag.as_bytes());
    bytes
}

/// A `data:` address of a PNG that is long enough to be an embedded image, and
/// its base64 text.
pub(crate) fn data_uri(tag: &str) -> (String, String) {
    let encoded = base64::engine::general_purpose::STANDARD.encode(png(&tag.repeat(200)));
    (format!("data:image/png;base64,{encoded}"), encoded)
}

fn project(files: &[(&str, Vec<u8>)]) -> (tempfile::TempDir, RootFs) {
    let dir = tempfile::tempdir().unwrap();
    for (path, bytes) in files {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
    let root = RootFs::for_root(dir.path());
    (dir, root)
}

// DIM-FR-QFDV, DIM-FR-TSCK: the bytes of an embedded image go, wherever it is,
// and every other character and line stays.
#[test]
fn the_reduced_text_has_a_mark_in_the_place_of_the_bytes() {
    let (uri, encoded) = data_uri("a");
    let text = format!("é one\n![A]({uri})\n<img src=\"{uri}\">\nlast\n");
    let reduced = reduce(&text);
    assert!(!reduced.text.contains(&encoded[..40]), "{}", reduced.text);
    let id = reduced.embedded.keys().next().expect("one image").clone();
    let mark = format!("data:image/png;base64,[image-{id}-left-out]");
    assert_eq!(reduced.text, format!("é one\n![A]({mark})\n<img src=\"{mark}\">\nlast\n"));
    assert_eq!(reduced.embedded[&id].bytes(), Some(png(&"a".repeat(200))));
    assert_eq!(reduce(&reduced.text).text, reduced.text, "a second time changes nothing");
    assert!(holds_mark(&reduced.text) && !holds_mark(&text));

    // An example in the text of a document is not an image.
    for same in ["data:image/png;base64,AAAA", "data:text/plain;base64,", "no image"] {
        assert_eq!(reduce(same).text, same);
    }
}

// AGC-FR-FYVS: a character offset of the whole text, in the reduced text.
#[test]
fn an_offset_of_the_whole_text_moves_with_the_marks() {
    let (uri, encoded) = data_uri("a");
    let text = format!("é![A]({uri})middle![A]({uri})end");
    let reduced = reduce(&text);
    let chars = |t: &str, part: &str| t[..t.find(part).unwrap()].chars().count();
    for part in ["![A]", "middle", "end"] {
        assert_eq!(reduced.offset_of(chars(&text, part)), chars(&reduced.text, part), "{part}");
    }
    let inside = chars(&text, &encoded) + 9;
    assert_eq!(reduced.offset_of(inside), chars(&reduced.text, "[image-"));
    assert_eq!(reduced.offset_of(text.chars().count()), reduced.text.chars().count());
}

// DIM-FR-IIQW, DIM-FR-HAYG, DIM-FR-VMHD, DIM-FR-VXBP, DIM-FR-LDTL: the image
// that a destination names, from the folder of its document, and each refusal.
#[test]
fn a_view_reads_an_image_of_the_project_alone() {
    let large = [png(""), vec![0; place::MAX_IMAGE_BYTES as usize]].concat();
    let (dir, root) = project(&[
        ("docs/guide.md", b"text".to_vec()),
        ("docs/img/a b.png", png("a")),
        ("top.jpg", png("top")),
        (".env", b"SECRET=1".to_vec()),
        ("docs/fake.png", b"SECRET=1".to_vec()),
        ("docs/large.png", large),
    ]);
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("o.png"), png("o")).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(outside.path().join("o.png"), dir.path().join("docs/link.png"))
        .unwrap();
    let absolute = root.path().join("docs/guide.md").to_string_lossy().into_owned();
    let elsewhere = outside.path().join("other.md").to_string_lossy().into_owned();
    let doc = Some("docs/guide.md");
    let read = |document: Option<&str>, destination: &str| {
        read_image_for_view(&root, document, destination)
            .map(|image| {
                let bytes = base64::engine::general_purpose::STANDARD.decode(image.data).unwrap();
                (image.media_type, bytes)
            })
            .map_err(Unseen::code)
    };
    let shown = |tag: &str| Ok(("image/png".to_string(), png(tag)));
    for (document, destination, expected) in [
        (doc, "img/a%20b.png", shown("a")),
        (doc, "./img/a b.png?raw=1#x", shown("a")),
        (doc, "img%5Ca%20b.png", shown("a")),
        (doc, "..%5C..%5Co.png", Err("image_outside_project")),
        // The type is the one of the bytes and not of the name.
        (doc, "../top.jpg", shown("top")),
        (Some(absolute.as_str()), "../top.jpg", shown("top")),
        (None, "docs/img/a b.png", shown("a")),
        (doc, "https://example.com/a.png", Err("image_outside_project")),
        (doc, "//example.com/a.png", Err("image_outside_project")),
        (doc, "file:///etc/hosts", Err("image_outside_project")),
        (doc, "/etc/hosts", Err("image_outside_project")),
        (doc, "../../o.png", Err("image_outside_project")),
        (doc, "%2e%2e/../../o.png", Err("image_outside_project")),
        (doc, "", Err("image_outside_project")),
        (Some(elsewhere.as_str()), "o.png", Err("image_outside_project")),
        (doc, "img/none.png", Err("image_not_found")),
        (doc, "img", Err("image_not_found")),
        #[cfg(unix)]
        (doc, "link.png", Err("image_not_found")),
        (doc, "../.env", Err("image_not_supported")),
        (doc, "fake.png", Err("image_not_supported")),
        (doc, "large.png", Err("image_too_large")),
    ] {
        assert_eq!(read(document, destination), expected, "{document:?} {destination}");
    }
}

// DIM-FR-QWQX, DIM-FR-JDRV, DIM-FR-RCDQ, DIM-FR-SBUW, DIM-FR-DXSM.
#[test]
fn the_image_list_names_each_image_with_its_state() {
    let bmp = [b"BM".to_vec(), vec![0; 80]].concat();
    let (_dir, root) = project(&[("docs/a.png", png("a")), ("docs/b.bmp", bmp)]);
    let (uri, _) = data_uri("e");
    let text = format!(
        "![Login\nflow](a.png) again ![x](a.png)\n\n![]({uri})\n\n![Logo](https://example.com/l.png)\n\n\
         ![gone](no.png) ![out](../../x.png) ![old][b]\n\n`![code](c.png)`\n\n[b]: b.bmp\n"
    );
    let reduced = reduce(&text);
    let id = reduced.embedded.keys().next().unwrap();
    let place = Place::of(root.access(), root.path(), Some("docs/g.md"));
    let list = |accepts| image_list(&reduced.text, &reduced, Some(&place), accepts).unwrap();
    let lines = format!(
        "[Images in this text: 6.\n1. a.png \"Login flow\" (image/png, 9 bytes)\n\
         2. image-{id} (image/png, 208 bytes)\n\
         3. https://example.com/l.png \"Logo\": web address, not loaded\n\
         4. no.png \"gone\": no such file\n5. ../../x.png \"out\": outside the project\n\
         6. b.bmp \"old\": not a supported image type"
    );
    assert_eq!(list(None), format!("{lines}]"));
    assert_eq!(list(Some(true)), format!("{lines}\nUse view_image to see one of them.]"));
    assert_eq!(
        list(Some(false)),
        format!("{lines}\nThe model of this turn does not accept images.]")
    );
    // A part of the text has its own images, with a definition outside the part.
    let from = reduced.text.find("![old]").unwrap();
    let part = &reduced.text[from..from + 9];
    let listed = image_list(part, &reduced, Some(&place), None).unwrap();
    assert!(listed.starts_with("[Images in this text: 1.\n1. b.bmp"), "{listed}");
    assert_eq!(image_list("no image", &reduce("no image"), None, None), None);

    // A document outside the project shows its embedded images alone.
    let far = image_list(&reduced.text, &reduced, None, None).unwrap();
    assert!(far.contains("1. a.png \"Login flow\": outside the project"), "{far}");
    assert!(far.contains("(image/png, 208 bytes)"), "{far}");

    let many: String = (0..LISTED_IMAGES + 3).map(|n| format!("![i](n{n}.png)\n")).collect();
    let reduced = reduce(&many);
    let listed = image_list(&reduced.text, &reduced, None, None).unwrap();
    assert!(listed.ends_with("3 more images are not named here.]"), "{listed}");
}

// VIM-FR-AZWK.
#[test]
fn an_embedded_image_is_named_in_each_form() {
    for name in [
        "3fa9c1d2",
        "image-3fa9c1d2",
        "[image-3fa9c1d2-left-out]",
        "data:image/png;base64,[image-3fa9c1d2-left-out]",
    ] {
        assert_eq!(id_in(name).as_deref(), Some("3fa9c1d2"), "{name}");
    }
    for name in ["docs/a.png", "image-3fa9", "image-3FA9C1D2", ""] {
        assert_eq!(id_in(name), None, "{name}");
    }
}

// DIM-FR-VLXU: the answer of the command: its payload, a refusal with one record
// of the code alone, and no project.
#[test]
fn the_command_answers_with_the_image_or_a_code() {
    use crate::logging::{LogBuffer, LogFilter, LogLevel, Unpublished};
    static BUFFER: LogBuffer = LogBuffer::new();
    let (_dir, root) = project(&[("docs/a.png", png("a"))]);
    let ask = |root: Option<&RootFs>, name: &str| {
        commands::serve(&Unpublished, &BUFFER, root, Some("docs/secret-plan.md"), name)
    };
    let shown = serde_json::to_value(ask(Some(&root), "a.png").unwrap()).unwrap();
    assert_eq!(shown, serde_json::json!({ "mediaType": "image/png", "data": "iVBORw0KGgph" }));
    assert_eq!(ask(None, "a.png").unwrap_err(), "no_project_open");
    assert_eq!(ask(Some(&root), "private.png").unwrap_err(), "image_not_found");
    let filter = LogFilter { min_level: LogLevel::Debug, ..LogFilter::default() };
    let records = BUFFER.query(&filter, None, 10).unwrap().records;
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].level, LogLevel::Debug);
    let record = serde_json::to_string(&records).unwrap();
    assert!(record.contains("image_not_found"), "{record}");
    assert!(!record.contains("private") && !record.contains("secret-plan"), "{record}");
}
