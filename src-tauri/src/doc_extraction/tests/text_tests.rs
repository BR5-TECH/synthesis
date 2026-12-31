//! Tests of a plain text or Markdown file (CMS-FR-HWQB, CMS-FR-TXNV,
//! CMS-FR-PTKT, CMS-FR-NHCE).

use super::*;
use base64::Engine as _;

fn uri(media_type: &str, bytes: &[u8]) -> String {
    format!("data:{media_type};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes))
}

/// A small PNG whose base64 is long enough to be an embedded image. Each
/// `seed` gives other bytes.
fn small_png(seed: u8) -> Vec<u8> {
    let picture = image::RgbImage::from_fn(16, 16, |x, y| {
        image::Rgb([(x * 37 + y * 91) as u8 ^ seed, (x * y * 13) as u8, seed])
    });
    let mut out = std::io::Cursor::new(Vec::new());
    picture.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

fn utf16(text: &str, mark: [u8; 2], unit: fn(u16) -> [u8; 2]) -> Vec<u8> {
    mark.into_iter().chain(text.encode_utf16().flat_map(unit)).collect()
}

// CMS-FR-HWQB, CMS-FR-LZZV: how the bytes of a text file decode, and which
// files are refused. The text is the same as in the file, with its white
// space.
#[test]
fn a_text_file_decodes_or_has_a_typed_refusal() {
    let text = "# Añb €\r\n\n  - item\n";
    let kept = |text: &str| Ok(vec![DocBlock::Text(text.to_string())]);
    let unreadable = || Err(ExtractError::Unreadable("text: a NUL character".to_string()));
    let cases = [
        ("utf-8", text.as_bytes().to_vec(), kept(text)),
        ("utf-8 with a mark", [b"\xEF\xBB\xBF", text.as_bytes()].concat(), kept(text)),
        ("utf-16 le", utf16(text, [0xFF, 0xFE], u16::to_le_bytes), kept(text)),
        ("utf-16 be", utf16(text, [0xFE, 0xFF], u16::to_be_bytes), kept(text)),
        ("utf-16 with an odd last byte", b"\xFF\xFEa\x00b".to_vec(), kept("a\u{FFFD}")),
        ("latin-1", b"caf\xE9 au lait".to_vec(), kept("caf\u{FFFD} au lait")),
        ("binary", b"PK\x03\x04\x00\x00".to_vec(), unreadable()),
        ("empty", Vec::new(), Err(ExtractError::NoText)),
        ("white space", b" \n\t\n".to_vec(), Err(ExtractError::NoText)),
        ("above the largest limit", vec![b'x'; MAX_TEXT_BYTES + 1], Err(ExtractError::TooLarge)),
    ];
    for (name, bytes, expected) in cases {
        let found = extract(DocumentKind::Text, bytes).map(|document| document.blocks);
        assert!(found == expected, "{name}");
    }
}

// CMS-FR-TXNV, CMS-FR-NHCE: an embedded image stands after the reference that
// shows it, also where its definition is at the end of the file. One that no
// reference shows stands after its line. An image that is shown two times is
// one block, a small image is not left out, and a path or a web address stays
// as text.
#[test]
fn an_embedded_image_stands_where_the_text_shows_it() {
    let (a, b, c) = (small_png(1), small_png(2), small_png(3));
    let markdown = format!(
        "One ![A]({}) two\n\n![B][b] three\n\n<p><img src=\"{}\"> four</p>\n\n\
         five ![A again]({}) ![file](x.png) ![web](https://example.com/y.png)\n\n[b]: <{}>\n",
        uri("image/png", &a),
        uri("image/png", &c),
        uri("image/png", &a),
        uri("image/png", &b),
    );
    let found = blocks(DocumentKind::Text, markdown.into_bytes());
    let mut texts = Vec::new();
    let mut images = Vec::new();
    for block in &found {
        match block {
            DocBlock::Text(text) => texts.push(text.as_str()),
            DocBlock::Image { media_type, data, ordinal } => {
                assert_eq!(media_type, "image/png");
                images.push((texts.len(), *ordinal, data));
            }
            DocBlock::ImageMetadata { .. } => panic!("each image has its bytes"),
        }
    }
    assert_eq!(images, vec![(1, 1, &a), (2, 2, &b), (3, 3, &c)]);
    assert_eq!(texts.len(), 4);
    assert!(texts[0].starts_with("One ![A](data:image/png;base64,[image-"), "{}", texts[0]);
    assert!(texts[1].starts_with(" two\n") && texts[1].ends_with("![B][b]"), "{}", texts[1]);
    assert!(texts[2].starts_with(" three\n") && texts[2].ends_with(" four</p>\n"), "{}", texts[2]);
    assert!(texts[3].contains("![file](x.png) ![web](https://example.com/y.png)"), "{}", texts[3]);
    let whole = texts.concat();
    for picture in [&a, &b, &c] {
        let base64 = base64::engine::general_purpose::STANDARD.encode(picture);
        assert!(!whole.contains(&base64), "no base64 in the text");
    }
}

// CMS-FR-PTKT: the type comes from the bytes. A type that a model accepts is
// sent as it is, another raster format becomes a PNG, and a picture whose
// header does not read is metadata.
#[test]
fn an_embedded_image_is_sent_in_a_type_that_a_model_accepts() {
    let webp = [b"RIFF\x00\x01\x00\x00WEBPVP8 ".as_slice(), &[7; 240]].concat();
    let svg = format!("<svg xmlns=\"http://www.w3.org/2000/svg\">{}</svg>", "<g/>".repeat(80));
    let cut = [b"\x89PNG\r\n\x1a\n".as_slice(), &[9; 240]].concat();
    let cases = [
        ("jpeg", "image/png", jpeg(64, 64), "I1:image/jpeg", true),
        ("gif", "image/gif", gif(64, 64), "I1:image/gif", true),
        ("webp", "image/webp", webp, "I1:image/webp", true),
        ("bmp", "image/bmp", bmp(64, 64), "I1:image/png", false),
        ("svg", "image/svg+xml", svg.into_bytes(), "M1:application/octet-stream", false),
        ("damaged png", "image/png", cut, "M1:application/octet-stream", false),
    ];
    for (name, claimed, bytes, expected, same) in cases {
        let found =
            blocks(DocumentKind::Text, format!("![x]({})\n", uri(claimed, &bytes)).into_bytes());
        assert_eq!(shape(&found)[1], expected, "{name}");
        if let DocBlock::Image { data, .. } = &found[1] {
            let format = image::guess_format(data).expect(name).to_mime_type();
            assert!(expected.ends_with(format), "{name}: the type is the one of the bytes");
            assert_eq!(*data == bytes, same, "{name}: the bytes are sent as they are");
        }
    }
}

// CMS-FR-NHCE: the images past the cap are metadata.
#[test]
fn the_embedded_images_past_the_cap_are_metadata() {
    let count = MAX_DOCUMENT_IMAGES + 2;
    let markdown: String = (0..count)
        .map(|n| format!("![n]({})\n\n", uri("image/png", &small_png(n as u8))))
        .collect();
    let found: Vec<String> = shape(&blocks(DocumentKind::Text, markdown.into_bytes()))
        .into_iter()
        .filter(|line| !line.starts_with("T:"))
        .collect();
    assert_eq!(found.len(), count);
    assert_eq!(found[MAX_DOCUMENT_IMAGES - 1], format!("I{MAX_DOCUMENT_IMAGES}:image/png"));
    assert_eq!(found[MAX_DOCUMENT_IMAGES], format!("M{}:image/png", MAX_DOCUMENT_IMAGES + 1));
}
