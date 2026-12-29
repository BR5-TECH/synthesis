//! How a text is divided into chunks (BMI-FR-06, BMI-FR-UILV, BMI-FR-IFYH, BMI-FR-CZMJ,
//! BMI-FR-XXQG).

use super::*;
use crate::bm25_index::chunking::chunk_file;
use crate::bm25_index::units::estimated_tokens;

/// `count` numbered requirements, each of about `words` words.
fn requirements(count: usize, words: usize) -> String {
    let item =
        |n| format!("{n}. **ABC-FR-{n}** The panel {}.\n", "shows one more row ".repeat(words / 4));
    (1..=count).map(item).collect()
}

/// BMI-FR-06.
const LIMIT: usize = 400;

// BMI-FR-06, BMI-FR-UILV: no chunk is above the limit, whatever the text is, the chunks hold
// the whole text in its order, and each one ends at the coarsest unit that fits.
#[test]
fn each_chunk_is_bounded_and_no_text_is_lost() {
    let sentence = "The relay keeps its state in memory and loses it at a restart. ";
    let paragraph = format!("{}\n\n", sentence.repeat(4).trim());
    for (name, text, end) in [
        ("paragraphs", paragraph.repeat(40), "restart.\n\n"),
        ("one long paragraph", sentence.repeat(200), "restart. "),
        ("one long sentence", "and again the same word ".repeat(400), " "),
        ("no space at all", "ü".repeat(9_000), "ü"),
        ("encoded letters", "aGVsbG8gd29ybGQ".repeat(900), ""),
        ("a list", requirements(60, 40), "row .\n"),
        ("one long item", format!("- {}\n- short\n", sentence.repeat(60)), "restart. "),
        ("lines", "key = value\n".repeat(900), "value\n"),
    ] {
        let chunks = chunk_text(&text);
        assert!(chunks.len() > 2, "{name}: {}", chunks.len());
        assert!(chunks.iter().all(|chunk| estimated_tokens(chunk) <= LIMIT), "{name}");
        let ends = chunks[..chunks.len() - 1].iter().all(|chunk| chunk.ends_with(end));
        assert!(ends, "{name}: {chunks:?}");
        assert_eq!(chunks.concat(), text, "{name}");
    }
}

// BMI-FR-UILV, BMI-FR-IFYH: a long list is cut between its items, and each chunk says where
// it stands. A heading is never alone where its section has text.
#[test]
fn a_long_list_is_cut_between_requirements_and_keeps_its_place() {
    let list = requirements(40, 40);
    let text = format!("# Agent delegation\n\nIntro.\n\n## Requirements\n\n### Limits\n\n{list}");
    let chunks = chunk_text(&text);
    assert!(chunks[0].starts_with("# Agent delegation\n"), "{}", chunks[0]);
    assert!(chunks[1].starts_with("Agent delegation\n\n## Requirements\n"), "{}", chunks[1]);
    let first = "Agent delegation › Requirements\n\n### Limits\n\n1. **ABC-FR-1**";
    assert!(chunks[2].starts_with(first), "{}", chunks[2]);
    assert!(chunks.len() > 5);
    for chunk in &chunks[3..] {
        let body = chunk.strip_prefix("Agent delegation › Requirements › Limits\n\n");
        let body = body.unwrap_or_else(|| panic!("{chunk}"));
        assert!(body.starts_with(|c: char| c.is_ascii_digit()), "{body}");
        assert!(body.ends_with("row .\n"), "{body}");
    }
}

// BMI-FR-IFYH: a deep path keeps its first and its last headings, and there is no line where
// no heading stands above.
#[test]
fn the_context_line_is_short() {
    let deep: String = (1..=6)
        .map(|level| {
            format!(
                "{} {level} {}\n\ntext\n\n",
                "#".repeat(level),
                "specification of panels ".repeat(5)
            )
        })
        .collect();
    let last = chunk_text(&deep).pop().unwrap();
    let line = last.lines().next().unwrap();
    assert!(line.starts_with("1 spec") && line.contains(" › 5 spec"), "{line}");
    assert!(estimated_tokens(line) <= 100, "{line}");
    assert!(line.split(" › ").all(|place| place.chars().count() <= 80), "{line}");
    assert_eq!(chunk_text("# A\n\na\n\n# B\n\nb\n"), ["# A\n\na\n\n", "# B\n\nb\n"]);
}

// BMI-FR-UILV, BMI-FR-06: each part of a long table has its header one time and at least one
// row, wherever the table starts in its section. Long headings in a script where each letter
// is a token leave room for the rows, and the text always comes to its end.
#[test]
fn a_long_table_repeats_its_header() {
    let wide = "заголовок раздела с длинным именем и ещё словами для проверки границы строки";
    let long_row = "значение ".repeat(24);
    let short_row = "The meaning of the key ";
    for (name, top, words, row) in [
        ("after its heading", "# Keys".to_string(), 0, short_row),
        ("near the end of a chunk", "# Keys".to_string(), 385, short_row),
        ("at the end of a chunk", "# Keys".to_string(), 395, short_row),
        ("long headings", format!("# {wide}\n\n## {wide}"), 0, long_row.as_str()),
    ] {
        let header = "| Key | Meaning |\n|---|---|\n";
        let rows: String = (0..90).map(|n| format!("| k{n} | {row}|\n")).collect();
        let intro = "word ".repeat(words);
        let chunks = chunk_text(&format!("{top}\n\n{intro}\n\n{header}{rows}"));
        assert!(chunks.len() > 2, "{name}");
        for chunk in &chunks {
            assert!(estimated_tokens(chunk) <= LIMIT, "{name}: {chunk}");
            let headers = chunk.matches("| Key |").count();
            assert_eq!(chunk.matches("|---|").count(), headers, "{name}: {chunk}");
            assert_eq!(headers, usize::from(chunk.contains("| k")), "{name}: {chunk}");
        }
        assert_eq!(chunks.concat().matches("| k").count(), 90, "{name}");
    }
}

// BMI-FR-CZMJ: a chunk of a text or of a PDF repeats the end of the one before it, names the
// document, and for a PDF the page of its new text. A `#` is no heading there.
#[test]
fn a_text_with_no_structure_is_cut_at_sentences_with_an_overlap() {
    let page = |n: usize| -> String {
        (0..12)
            .map(|s| format!("Page {n} has the sentence {s} about\nthe relay and its keys. "))
            .collect()
    };
    let pages: Vec<String> = (1..=6).map(page).collect();
    let pdf = chunk_file(&pages.join("\u{c}"), &Cut::Pdf("paper.pdf".into()));
    assert!(pdf.len() > 2);
    assert!(pdf[0].starts_with("paper.pdf › page 1\n\nPage 1 has the sentence 0"), "{}", pdf[0]);
    for (before, chunk) in pdf.iter().zip(&pdf[1..]) {
        let (line, body) = chunk.split_once("\n\n").unwrap();
        let sentences: Vec<&str> = body.split_inclusive("keys. ").collect();
        assert!(before.ends_with(&sentences[..2].concat()), "{body}");
        let page = sentences[2].trim().strip_prefix("Page ").unwrap().split(' ').next().unwrap();
        assert_eq!(line, format!("paper.pdf › page {page}"));
        assert!(estimated_tokens(chunk) <= LIMIT && !chunk.contains('\u{c}'));
    }
    let text = format!("# not a heading\n\n{}", "It is plain. It is text.\n\n".repeat(120));
    let text = chunk_file(&text, &Cut::Text("notes.txt".into()));
    assert!(text[0].starts_with("notes.txt\n\n# not a heading\n\nIt is plain."), "{}", text[0]);
    assert!(text[1].starts_with("notes.txt\n\nIt is plain. It is text.\n\nIt is"), "{}", text[1]);

    // The lines of a long paragraph are no place to cut, and a long sentence is not repeated.
    let long = format!("The relay {} at a\nrestart. ", "keeps its state in the memory ".repeat(12));
    let text = chunk_file(&long.repeat(12), &Cut::Text("notes.txt".into()));
    assert!(text.len() > 2);
    for chunk in &text {
        assert!(chunk.starts_with("notes.txt\n\nThe relay keeps"), "{chunk}");
        assert!(chunk.ends_with("restart. ") && estimated_tokens(chunk) <= LIMIT, "{chunk}");
    }
    assert_eq!(text.concat().matches("restart.").count(), 12);
}

// BMI-FR-XXQG: an embedded picture leaves its kind and its description. Another text with the
// same mark stays.
#[test]
fn the_bytes_of_an_embedded_picture_are_in_no_chunk() {
    let bytes = "iVBORw0KGgo+/A=".repeat(400);
    let text = format!(
        "# Panel\n\n![The panel](data:image/png;base64,{bytes}) shows it.\n\n[p]: <data:image/png;base64,{bytes}>\n\nUse `;base64,QUJD` here.\n"
    );
    assert_eq!(
        chunk_text(&text),
        ["# Panel\n\n![The panel](data:image/png) shows it.\n\n[p]: <data:image/png>\n\nUse `;base64,QUJD` here.\n"]
    );
}
