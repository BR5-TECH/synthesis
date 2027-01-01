//! The tests of the parts of one HLD file and of the index of several
//! (`HLI-hld-index.md` HLI-FR-ZKQA to HLI-FR-WQSZ). Everything here is pure.

use super::index::{component_of, index_of, HldIndex};
use super::parse::{lines_text, parse_parts, PartKind};
use crate::flow_delivery::IssueReference;
use crate::project_settings::factory_settings::Component;

const HLD: &str = "\
# Product

## Debugging

The debugger shows what happened.

- **Causal debugging above waveforms.** The user sees why.
  - TF-6.2 The tool shall show the cause of a value.
  - **TF-6.3 Replay.** The tool shall replay a run.
- **Export.** The user takes a view away.

| Id | Requirement |
|---|---|
| REQ-001 | The export shall keep UTF-8 |

[TF-7] The tool shall start in one second.

```text
- **Never.** FA-9 In code.
```

## Views

### Export

The export view.
";

/// The kind, requirement ID, title, section, and line of a part.
type Row = (PartKind, Option<String>, String, Option<String>, usize);

fn parts(text: &str) -> Vec<Row> {
    parse_parts(text).into_iter().map(|p| (p.kind, p.id, p.title, p.section, p.line)).collect()
}

/// HLI-FR-ZKQA, HLI-FR-WPTD, HLI-FR-MCVE, HLI-FR-SJRB, HLI-FR-JZTS: the parts
/// of a free-text HLD, with their kind, ID, title, section, and line.
#[test]
fn a_document_has_sections_business_features_and_requirements() {
    use PartKind::{Feature as F, Requirement as R, Section as S};
    let found = parts(HLD);
    let expected = [
        (S, None, "Product", None, 1),
        (S, None, "Debugging", Some("Product"), 3),
        (F, None, "Causal debugging above waveforms", Some("Debugging"), 7),
        (R, Some("TF-6.2"), "The tool shall show the cause of a value", Some("Debugging"), 8),
        (R, Some("TF-6.3"), "Replay", Some("Debugging"), 9),
        (F, None, "Export", Some("Debugging"), 10),
        (R, Some("REQ-001"), "The export shall keep UTF-8", Some("Debugging"), 14),
        (R, Some("TF-7"), "The tool shall start in one second", Some("Debugging"), 16),
        (S, None, "Views", Some("Product"), 22),
        (S, None, "Export", Some("Views"), 24),
    ];
    let expected: Vec<_> = expected
        .iter()
        .map(|(k, id, title, section, line)| {
            let owned = |s: &str| s.to_string();
            (*k, id.map(owned), owned(title), section.map(owned), *line)
        })
        .collect();
    assert_eq!(found, expected);
}

/// HLI-FR-QYDF, HLI-FR-DNWK: the name of a part, and what resolves to it.
#[test]
fn a_part_has_a_name_that_a_ticket_uses() {
    let index = index_of(vec![("docs/HLD.md".into(), Some(HLD.into()))], &[]);
    let name = |wanted: &str| index.resolve(wanted).map(|(_, p)| (p.key.clone(), p.line));
    for (wanted, found) in [
        ("TF-6.2", Some(("TF-6.2", 8))),
        ("replay", Some(("TF-6.3", 9))),
        ("**causal  debugging above waveforms**.", Some(("Causal debugging above waveforms", 7))),
        ("Export", Some(("Export", 10))),
        ("Views > Export", Some(("Views > Export", 24))),
        ("Nothing", None),
        ("", None),
    ] {
        let found = found.map(|(key, line)| (key.to_string(), line));
        assert_eq!(name(wanted), found, "{wanted}");
    }
}

/// HLI-FR-GGAY: a part that moves, also to another level, keeps its hash. A
/// changed word changes it.
#[test]
fn a_moved_part_keeps_its_hash() {
    let hash = |text: &str, id: &str| {
        let found = parse_parts(text).into_iter().find(|p| p.id.as_deref() == Some(id));
        found.unwrap().text_hash
    };
    let before = "## A\n\n- TF-1 It waits.\n  More.\n\n## B\n";
    let moved = "## A\n\n## B\n\n- Group\n    - TF-1 It waits.   \n      More.\n";
    assert_eq!(hash(before, "TF-1"), hash(moved, "TF-1"));
    assert_ne!(hash(before, "TF-1"), hash(&before.replace("More", "Less"), "TF-1"));
}

/// HLI-FR-UXHN: a hidden ID is the ID of its part, and no title and no text
/// holds the comment.
#[test]
fn a_hidden_id_is_read_and_never_shown() {
    for (name, text, expected) in [
        ("list item", "- **Brief.** <!-- id: FA-20 --> It says.", Some(("FA-20", "Brief"))),
        ("no spaces", "- **Brief.**<!--id:FA-20-->", Some(("FA-20", "Brief"))),
        ("heading", "### Brief <!-- id: FA-20 -->", Some(("FA-20", "Brief"))),
        ("visible wins", "- **FA-1 Brief.** <!-- id: FA-20 -->", Some(("FA-1", "Brief"))),
        ("after a comment", "- **B.** <!-- note --> <!-- id: A-2 -->", Some(("A-2", "B"))),
        ("other comment", "- **Brief.** <!-- FA-20 -->", None),
        ("not closed", "- **Brief.** <!-- id: FA-20", None),
        ("empty comment", "- **Brief.** <!--> id: FA-20 -->", None),
    ] {
        let part = parse_parts(text).into_iter().next().unwrap();
        let got = part.id.as_deref().map(|id| (id, part.title.as_str()));
        assert_eq!(got, expected, "{name}");
    }
    let marked = "- **Outer.** x\n  - **Inner.** <!-- id: A-2 --> y";
    assert_eq!(lines_text(marked, 1, 3), "- **Outer.** x\n  - **Inner.** y");
}

/// HLI-FR-OBQV: a file has the component whose path holds it; the longest
/// path wins, and a file under no component path has none.
#[test]
fn a_file_takes_the_component_whose_path_holds_it() {
    let components = vec![
        Component { name: "app".into(), path: "app/".into() },
        Component { name: "core".into(), path: "app/core".into() },
    ];
    assert_eq!(component_of("app/HLD.md", &components).as_deref(), Some("app"));
    assert_eq!(component_of("app/core/HLD.md", &components).as_deref(), Some("core"));
    assert_eq!(component_of("application/HLD.md", &components), None, "a prefix is no folder");
    assert_eq!(component_of("docs/HLD.md", &components), None);
}

fn index(files: &[(&str, Option<&str>)]) -> HldIndex {
    let files = files.iter().map(|(p, t)| (p.to_string(), t.map(str::to_string))).collect();
    index_of(files, &[Component { name: "core".into(), path: "core".into() }])
}

/// HLI-FR-KXUJ, HLI-FR-WQSZ: the files keep the order of the settings; a
/// missing file has no part; the first occurrence of an ID is the requirement
/// and each other one is a duplicate with its path and line.
#[test]
fn the_index_keeps_the_first_occurrence_of_each_id() {
    let found = index(&[
        ("docs/HLD.md", Some("- A-1 One.\n- A-2 Two.\n- A-1 Again.")),
        ("app/HLD.md", None),
        ("core/HLD.md", Some("- A-2 Two again.\n- C-1 Core.")),
    ]);
    let files: Vec<(&str, Option<&str>, bool, Vec<&str>)> = found
        .files
        .iter()
        .map(|f| {
            let keys = f.parts.iter().map(|x| x.key.as_str()).collect();
            (f.path.as_str(), f.component.as_deref(), f.missing, keys)
        })
        .collect();
    assert_eq!(
        files,
        [
            ("docs/HLD.md", None, false, vec!["A-1", "A-2"]),
            ("app/HLD.md", None, true, vec![]),
            ("core/HLD.md", Some("core"), false, vec!["C-1"]),
        ]
    );
    let dups: Vec<(&str, &str, usize)> =
        found.duplicates.iter().map(|d| (d.id.as_str(), d.path.as_str(), d.line)).collect();
    assert_eq!(dups, [("A-1", "docs/HLD.md", 3), ("A-2", "core/HLD.md", 1)]);
    assert_eq!(found.part_count(), 3);
}

/// HLI-FR-WQSZ: a conversion applies where a business feature or a heading of
/// level 3 to 6 has an ID, and not for the requirements of the author.
#[test]
fn legacy_ids_are_the_ids_of_features_and_headings() {
    for (name, text, expected) in [
        ("feature", "- **FA-1 Export.** The user takes a view.", true),
        ("hidden", "- **Export.** <!-- id: FA-1 --> The user takes a view.", true),
        ("heading", "### FA-1 Export\n\nA view.", true),
        ("requirement", "- **TF-1 Replay.** The tool shall replay.", false),
        ("plain item", "- TF-1 Replay the run.", false),
        ("no ID", "- **Export.** A view.", false),
    ] {
        assert_eq!(index(&[("h.md", Some(text))]).legacy_ids, expected, "{name}");
    }
}

/// HLI-FR-EKPW: a ticket reference that a person wrote belongs to the
/// innermost part that holds it. An anchor and a code block hold none.
#[test]
fn a_ticket_reference_belongs_to_the_innermost_part() {
    let text = "## Views\n\nSee [the list](#1-list), #7.\n\n- **Export.** Done in \
                https://github.com/a/b/issues/12 and `t-4`.\n\n```\n#99\n```\n";
    let found = index(&[("h.md", Some(text))]);
    let refs: Vec<(&str, Vec<&str>, Vec<&str>)> = found
        .parts()
        .map(|(_, p)| {
            let tickets = p.tickets.iter().map(String::as_str).collect();
            let code = p.code_tokens.iter().map(String::as_str).collect();
            (p.key.as_str(), tickets, code)
        })
        .collect();
    let export = ("Export", vec!["github.com/a/b#12"], vec!["t-4"]);
    assert_eq!(refs, [("Views", vec!["#7"], vec![]), export]);
    assert_eq!(found.named("t-4", None), ["Export"]);
    assert_eq!(found.named("issue-7", None), ["Views"]);

    // HLI-FR-EKPW: the address of an issue page names the issue of its own
    // repository alone.
    let issue = IssueReference {
        host: "github.com".into(),
        owner: "A".into(),
        repo: "B".into(),
        number: 12,
    };
    for (written, names) in [
        ("https://github.com/a/b/issues/12", true),
        ("[one](<https://GitHub.com/a/B/issues/12#issuecomment-1>)", true),
        ("[one](../../issues/12)", true),
        // A no-break space and an ideographic space, as pasted text holds them.
        ("\u{a0}https://github.com/a/b/issues/12", true),
        ("\u{3000}https://github.com/a/b/issues/12", true),
        ("https://github.com/other/library/issues/12", false),
        ("https://ghe.example.com/a/b/issues/12", false),
        ("a/b/issues/12", false),
    ] {
        let found = index(&[("h.md", Some(&format!("## Views\n\nSee {written}.")))]);
        assert_eq!(!found.named("issue-12", Some(&issue)).is_empty(), names, "{written}");
    }
}
