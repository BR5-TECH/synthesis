//! The tests of the features of one HLD file and of the index of several
//! (`HLI-hld-index.md` HLI-FR-MJIS to HLI-FR-WQSZ). Everything here is pure.

use super::assign::next_id;
use super::index::{component_of, index_of};
use super::parse::{
    feature_text, is_feature_id, parse_features, text_hash, titled_line, with_marker,
};
use crate::project_settings::factory_settings::Component;

const HLD: &str = "\
# Synthesis

## Capabilities

### Factory

Intro text.

- **FA-1 HLD.** The HLD is a document.
  - **HLD tree.** The author names the HLD files.
  - More detail.

- **FA-2 Roadmap from the HLD.** A planning agent proposes.
- **The author decides.** Not a feature: no ID.
1. **FA-3 Numbered.** A numbered item.

```markdown
- **FA-9 In code.** Never a feature.
### FA-10 In code too
```

#### FA-4 Heading feature.

Body of the heading feature.

- **FA-5 Nested in heading.** An item.

#### Plain heading

### Other capability

### FA-6 A level three feature

Text of FA-6.

##### FA-7 Deep

Deep text.
";

fn ids(text: &str) -> Vec<String> {
    parse_features(text).into_iter().map(|f| f.id).collect()
}

/// HLI-FR-MJIS: an ID is one token with no space that holds a `-` and a
/// digit.
#[test]
fn a_feature_id_holds_a_dash_and_a_digit() {
    for ok in ["FA-1", "PAY-3", "X-1a", "2024-ROAD"] {
        assert!(is_feature_id(ok), "{ok}");
    }
    for bad in ["FA1", "FA-", "The", "", "FA- 1", "-"] {
        assert!(!is_feature_id(bad), "{bad}");
    }
}

/// HLI-FR-MJIS, HLI-FR-JZTS: a feature starts at a list item with bold
/// `<ID> <title>.`, or at a heading of level 3 to 6 that starts with `<ID> `.
/// Text in a fenced code block is never a feature. The title has no final `.`.
#[test]
fn features_start_at_bold_list_items_and_headings() {
    let features = parse_features(HLD);
    let got: Vec<(&str, &str, usize)> =
        features.iter().map(|f| (f.id.as_str(), f.title.as_str(), f.line)).collect();
    assert_eq!(
        got,
        [
            ("FA-1", "HLD", 9),
            ("FA-2", "Roadmap from the HLD", 13),
            ("FA-3", "Numbered", 15),
            ("FA-4", "Heading feature", 22),
            ("FA-5", "Nested in heading", 26),
            ("FA-6", "A level three feature", 32),
            ("FA-7", "Deep", 36),
        ]
    );
    // A level 1 or 2 heading with an ID is no feature.
    assert!(ids("## FA-8 Too high\n# FA-9 Top").is_empty());
    // A list item with bold text that is only an ID has no title.
    assert!(ids("- **FA-8.** text").is_empty());
    assert_eq!(ids("* **FA-8 Star marker** text"), ["FA-8"]);
    assert_eq!(ids("2) **FA-8 Paren.** text"), ["FA-8"]);
}

/// HLI-FR-DHRD: the capability is the nearest level 3 heading above that is
/// not itself a feature.
#[test]
fn a_feature_takes_the_nearest_level_three_heading_as_its_capability() {
    let features = parse_features(HLD);
    let cap = |id: &str| features.iter().find(|f| f.id == id).and_then(|f| f.capability.clone());
    for id in ["FA-1", "FA-2", "FA-3", "FA-4", "FA-5"] {
        assert_eq!(cap(id).as_deref(), Some("Factory"), "{id}");
    }
    assert_eq!(cap("FA-6").as_deref(), Some("Other capability"), "a feature heading is skipped");
    assert_eq!(cap("FA-7").as_deref(), Some("Other capability"));
    assert_eq!(parse_features("- **A-1 Top.** x")[0].capability, None);
}

/// HLI-FR-JZTS, HLI-FR-GGAY: a list item's text holds its nested items; a
/// heading's text runs to the next heading of the same or a higher level. The
/// hash ignores the trailing space of each line and is stable.
#[test]
fn the_text_hash_covers_the_feature_text() {
    let features = parse_features(HLD);
    let hash = |id: &str| features.iter().find(|f| f.id == id).unwrap().text_hash.clone();
    let lines: Vec<&str> = HLD.split('\n').collect();
    assert_eq!(hash("FA-1"), text_hash(&lines[8..11]), "the item and its nested items");
    assert_eq!(hash("FA-2"), text_hash(&lines[12..13]));
    assert_eq!(hash("FA-4"), text_hash(&lines[21..26]), "to the next level 4 heading");
    assert_eq!(hash("FA-6"), text_hash(&lines[31..38]), "nested deeper headings stay in");

    // Trailing space does not change the hash; other text does.
    let spaced = HLD.replace("The HLD is a document.", "The HLD is a document.   ");
    let again = parse_features(&spaced);
    assert_eq!(again[0].text_hash, hash("FA-1"));
    assert_eq!(parse_features(HLD), features, "two reads give the same hashes");
    let edited = HLD.replace("More detail.", "Other detail.");
    assert_ne!(parse_features(&edited)[0].text_hash, hash("FA-1"));
    assert_eq!(parse_features(&edited)[1].text_hash, hash("FA-2"));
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

/// HLI-FR-KXUJ, HLI-FR-WQSZ: the files keep the order of the settings; a
/// missing file has no feature; the first occurrence of an ID is the feature
/// and each other one is a duplicate with its path and line.
#[test]
fn the_index_keeps_the_first_occurrence_of_each_id() {
    let index = index_of(
        vec![
            (
                "docs/HLD.md".into(),
                Some("- **A-1 One.** x\n- **A-2 Two.** y\n- **A-1 Again.** z".into()),
            ),
            ("app/HLD.md".into(), None),
            ("core/HLD.md".into(), Some("### A-2 Two again\n\n- **C-1 Core.** c".into())),
        ],
        &[Component { name: "core".into(), path: "core".into() }],
    );
    let files: Vec<(&str, Option<&str>, bool, Vec<&str>)> = index
        .files
        .iter()
        .map(|f| {
            (
                f.path.as_str(),
                f.component.as_deref(),
                f.missing,
                f.features.iter().map(|x| x.id.as_str()).collect(),
            )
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
        index.duplicates.iter().map(|d| (d.id.as_str(), d.path.as_str(), d.line)).collect();
    assert_eq!(dups, [("A-1", "docs/HLD.md", 3), ("A-2", "core/HLD.md", 1)]);
    assert_eq!(index.feature_count(), 3);
}

/// HLI-FR-MJIS, HLI-FR-OVEU, HLI-FR-PRNP, HLI-FR-TWFI: a feature carries its ID
/// in the title or in an ID marker. The marker is in no title, and a visible
/// ID counts before it.
#[test]
fn a_feature_can_hide_its_id_in_a_comment() {
    for (name, text, expected) in [
        ("list item", "- **Brief.** <!-- id: FA-20 --> It says.", Some(("FA-20", "Brief"))),
        ("no spaces", "- **Brief.**<!--id:FA-20-->", Some(("FA-20", "Brief"))),
        ("heading", "#### Brief <!-- id: FA-20 -->", Some(("FA-20", "Brief"))),
        ("level 3 heading", "### Brief <!-- id: FA-20 -->", Some(("FA-20", "Brief"))),
        ("visible wins", "- **FA-1 Brief.** <!-- id: FA-20 -->", Some(("FA-1", "Brief"))),
        ("first marker", "- **B.** <!-- id: A-1 --> <!-- id: A-2 -->", Some(("A-1", "B"))),
        ("after a comment", "- **B.** <!-- note --> <!-- id: A-2 -->", Some(("A-2", "B"))),
        ("no ID in it", "- **Brief.** <!-- id: soon -->", None),
        ("other comment", "- **Brief.** <!-- FA-20 -->", None),
        ("not closed", "- **Brief.** <!-- id: FA-20", None),
        ("empty comment", "- **Brief.** <!--> id: FA-20 -->", None),
        ("no bold text", "- Brief <!-- id: FA-20 -->", None),
        ("level 2 heading", "## Brief <!-- id: FA-20 -->", None),
        ("in a fence", "```\n- **Brief.** <!-- id: FA-20 -->\n```", None),
    ] {
        let got = parse_features(text);
        let got = got.first().map(|f| (f.id.as_str(), f.title.as_str()));
        assert_eq!(got, expected, "{name}");
    }
}

/// HLI-FR-GGAY, HLI-FR-PRNP: a marker that is added changes no hash, also on a
/// nested feature, and no agent reads it in the text of a feature.
#[test]
fn an_id_marker_changes_no_hash_and_no_text() {
    let plain = "- **A-1 Outer.** x\n  - **Inner.** y\n  - z";
    let marked = "- **A-1 Outer.** x\n  - **Inner.** <!-- id: A-2 --> y\n  - z";
    assert_eq!(parse_features(marked)[0].text_hash, parse_features(plain)[0].text_hash);
    assert_eq!(feature_text(marked, "A-1").as_deref(), Some(plain));
    assert_eq!(feature_text(marked, "A-2").as_deref(), Some("  - **Inner.** y"));
}

/// HLI-FR-EFVS: where the marker goes on each form of a line, and that the
/// line then has the ID and the title.
#[test]
fn a_marker_goes_after_the_title() {
    for (line, expected) in [
        ("- **Brief.** It says.", Some("- **Brief.** <!-- id: A-9 --> It says.")),
        ("  2) **Brief** x\r", Some("  2) **Brief** <!-- id: A-9 --> x\r")),
        ("#### Brief", Some("#### Brief <!-- id: A-9 -->")),
        ("### Brief ##  ", Some("### Brief <!-- id: A-9 --> ##  ")),
        ("## Brief", None),
        ("Plain text.", None),
        ("- **.**", None),
    ] {
        let titled = titled_line(line);
        let got = titled.as_ref().map(|t| with_marker(line, t.marker_at, "A-9"));
        assert_eq!(got.as_deref(), expected, "{line:?}");
        if let Some(new) = got {
            let again = titled_line(&new).unwrap();
            assert_eq!((again.id.as_deref(), again.title.as_str()), (Some("A-9"), "Brief"));
        }
    }
}

/// HLI-FR-RIKY, HLI-FR-OGPB: the prefix comes from the capability, and the
/// number is after the highest one that any file, plan item, or specification
/// names.
#[test]
fn the_next_id_follows_the_capability_and_is_never_used_again() {
    let index = |text: &str| index_of(vec![("docs/HLD.md".into(), Some(text.into()))], &[]);
    let hld = "### Factory\n- **FA-1 A.** x\n- **FA-7 B.** x\n- **ZZ-9 Odd.** x\n\
               ### DR: Drafts\n### Family\n### WS: Space\n- **WS-2 C.** x";
    for (name, capability, cited, expected) in [
        ("after the highest", Some("Factory"), vec![], "FA-8"),
        ("a removed feature that the plan cites", Some("Factory"), vec!["FA-30"], "FA-31"),
        ("another prefix does not count", Some("WS: Space"), vec!["FA-30"], "WS-3"),
        ("the code of an empty capability", Some("DR: Drafts"), vec![], "DR-1"),
        ("a prefix in use grows", Some("Family"), vec![], "FAM-1"),
        ("no capability", None, vec![], "FT-1"),
    ] {
        let cited: Vec<String> = cited.into_iter().map(str::to_string).collect();
        assert_eq!(next_id(&index(hld), &cited, capability), expected, "{name}");
    }
}
