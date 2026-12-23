//! The tests of the link from the specifications to the HLD
//! (`HLI-hld-index.md` HLI-FR-WWII, HLI-FR-WOLK, HLI-FR-KMWT, HLI-FR-SQWE,
//! HLI-FR-LDDU).

use serde_json::json;

use super::analysis::{gaps, FeaturePaths, PlanView};
use super::index::index_of;
use super::ops::load_gaps_impl;
use super::specs::{list_specification_links, parse_head, SpecLink};
use super::watch::touches_index;
use super::*;
use crate::delivery::github::tests::fake::Harness;
use crate::flow_validation::model::parse_valid;
use crate::logging::BUFFER;

// HLI-FR-WWII: the HLD line and its place.
#[test]
fn the_hld_line_names_the_features_of_a_specification() {
    let some = |ids: &[&str]| Some(ids.iter().map(|i| i.to_string()).collect::<Vec<_>>());
    for (name, text, expected) in [
        ("two", "# T\n\n**Spec code:** `ABC`\n**HLD:** FA-1, FA-9\n", some(&["FA-1", "FA-9"])),
        ("code marks and a repeat", "# T\n**HLD:** `FA-1`,FA-1 ,\n", some(&["FA-1"])),
        ("none", "# T\n**HLD:** none\n", some(&[])),
        ("no line", "# T\n\n## Intent\nFA-1\n", None),
        ("under a heading", "# T\n\n## Intent\n**HLD:** FA-1\n", None),
        ("in a fence", "# T\n```\n**HLD:** FA-1\n```\n", None),
        ("in a sentence", "# T\nThe line **HLD:** FA-1\n", None),
    ] {
        assert_eq!(parse_head(text), (Some("T".to_string()), expected), "{name}");
    }
    assert_eq!(parse_head(""), (None, None));
}

fn link(path: &str, hld: Option<&[&str]>) -> SpecLink {
    let hld = hld.map(|ids| ids.iter().map(|i| i.to_string()).collect());
    SpecLink { path: path.into(), title: path.into(), hld }
}

fn paths(feature_id: &str, paths: &[&str]) -> FeaturePaths {
    let paths = paths.iter().map(|p| p.to_string()).collect();
    FeaturePaths { feature_id: feature_id.into(), paths }
}

// HLI-FR-KMWT, HLI-FR-SQWE: a feature with no plan item is `specified` where a
// specification cites it and `unplanned` otherwise. A planned feature is
// neither. The other direction lists the specifications with no HLD line, and
// the IDs that the HLD does not hold.
#[test]
fn the_gaps_name_both_directions() {
    let hld = "- **A-1 One.** x\n- **A-2 Two.** y\n- **A-3 Three.** z";
    let index = index_of(vec![("docs/HLD.md".into(), Some(hld.into()))], &[]);
    let body = json!({ "version": 3, "items": [
        { "id": "f1", "kind": "feature", "name": "F1", "hld": ["A-1"] }
    ] });
    let doc = parse_valid(&body.to_string()).unwrap();
    let states = crate::flow_delivery::delivery_state(&doc, &[]).items;
    let links = [
        link("a.md", Some(&["A-1", "A-2"])),
        link("b.md", Some(&["A-2", "Z-9"])),
        link("ci.md", Some(&[])),
        link("old.md", None),
    ];
    let found = gaps(&index, &PlanView { document: &doc, states: &states }, &PlanFacts, &links);
    assert_eq!(found.unplanned, ["A-3"]);
    assert_eq!(found.specified, ["A-2"]);
    assert_eq!(found.specifications, [paths("A-1", &["a.md"]), paths("A-2", &["a.md", "b.md"])]);
    assert_eq!(found.off_hld_specifications, ["old.md"]);
    assert_eq!(found.unknown_specification_citations, [paths("Z-9", &["b.md"])]);
    // HLI-FR-OQWN: with no citation, the project does not use the HLD line.
    let plan = PlanView { document: &doc, states: &states };
    let unused = [link("ci.md", Some(&[])), link("old.md", None)];
    let found = gaps(&index, &plan, &PlanFacts, &unused);
    assert!(found.off_hld_specifications.is_empty());
}

// HLI-FR-WOLK, HLI-FR-SQWE, HLI-FR-LDDU: the links come from the files that the
// project holds as specifications, in path order, and follow an edit. A change
// of a specification touches the index, and a change of another document does
// not.
#[test]
fn the_links_are_read_from_the_specifications_of_the_project() {
    let h = Harness::new();
    h.write("docs/HLD.md", "- **A-1 One.** x\n- **A-2 Two.** y\n");
    h.write("specifications/ui/B-b.md", "# Beta\n**HLD:** A-1\n");
    h.write("specifications/core/A-a.md", "# Alpha\n");
    h.write("README.md", "# Readme\n**HLD:** A-2\n");
    // HLI-FR-QDVN: a file of an OpenSpec change is no specification yet.
    h.write("openspec/changes/add-x/proposal.md", "# X\n**HLD:** A-2\n");
    let links = || list_specification_links(&h.handle(), &h.root());
    let named = |path: &str, title: &str, hld: Option<&[&str]>| SpecLink {
        title: title.into(),
        ..link(path, hld)
    };
    let beta = named("specifications/ui/B-b.md", "Beta", Some(&["A-1"]));
    assert_eq!(links(), [named("specifications/core/A-a.md", "Alpha", None), beta.clone()]);
    h.write("specifications/core/A-a.md", "# Alpha\n**HLD:** A-2\n");
    assert_eq!(links(), [named("specifications/core/A-a.md", "Alpha", Some(&["A-2"])), beta]);
    let found = load_gaps_impl(&h.handle(), &BUFFER, &PlanFacts).unwrap();
    assert_eq!((found.unplanned.len(), found.specified.len()), (0, 2));

    let touches = |path: &str| touches_index(&h.root(), &[path.to_string()]);
    assert!(touches("specifications/core/A-a.md"));
    assert!(touches("specifications/core/removed.md"));
    assert!(!touches("openspec/changes/add-x/proposal.md"));
    assert!(!touches("README.md"));
    assert!(!touches("src/main.rs"));
}
