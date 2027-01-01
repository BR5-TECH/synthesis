//! The tests of the conversion of a project with HLD feature IDs
//! (`HLC-hld-conversion.md`): the pure plan, and the apply on an open project.

use std::collections::BTreeSet;

use serde_json::json;

use super::convert::{plan, Choice, IdKind, Sources, Ticket, NAME_TAKEN, NOT_WRITTEN, NO_TITLE};
use super::convert_apply::{apply_impl, preview_impl, ERR_CONVERSION_CHANGED};
use super::ops::load_gaps_impl;
use super::store::{self, PartDecision};
use super::PlanFacts;
use crate::delivery::github::tests::fake::Harness;
use crate::delivery::settings::{DeliverySettings, DeliverySourceChoice};
use crate::flow_validation::model::Kind;
use crate::logging::BUFFER;

pub(super) const HLD: &str = "\
# Product

### FA-9 Views

- **FA-1 Export.** The user takes a view. See FA-2.
- **Replay.** <!-- id: FA-2 --> The user sees a run again.
  - **TF-1 Speed.** <!-- id: TF-1 --> The tool shall replay in one second.
- **FA-3 Sharing.** The user sends a view.
";

pub(super) const SPECIFICATION: &str = "\
# Export

**Spec code:** `EXP`
**HLD:** FA-1, FA-3, TF-1

FA-1 states the export. TF-1 limits it.
";

fn ticket(item_id: &str, description: &str, entries: &[&str]) -> Ticket {
    Ticket {
        item_id: item_id.into(),
        kind: Kind::Feature,
        name: "FA-1 work".into(),
        description: Some(description.into()),
        entries: entries.iter().map(|e| e.to_string()).collect(),
    }
}

fn sources() -> Sources {
    Sources {
        hld: vec![("docs/HLD.md".into(), Some(HLD.into()))],
        components: Vec::new(),
        tickets: vec![ticket("issue-7", "Does FA-1, not FA-12.", &["FA-1", "FA-2", "TF-1"])],
        specifications: vec![("specifications/core/EXP-export.md".into(), SPECIFICATION.into())],
    }
}

pub(super) fn corrected() -> [Choice; 2] {
    [
        Choice { id: "FA-9".into(), kind: IdKind::Feature },
        Choice { id: "TF-1".into(), kind: IdKind::Requirement },
    ]
}

/// HLC-FR-WJMA, HLC-FR-DQTE, HLC-FR-NVPB, HLC-FR-LHCY, HLC-FR-AZQM,
/// HLC-FR-VMDK, HLC-FR-BXWR: each feature ID becomes a name in each text, and
/// each requirement ID stays.
#[test]
fn the_plan_replaces_each_feature_id_with_a_name() {
    // By the rule, a section with a `shall` is a requirement, and a linked
    // titled part is a feature. The author corrects both.
    let default = plan(&sources(), &[], &BTreeSet::new()).preview.ids;
    let kind = |id: &str| default.iter().find(|i| i.id == id).map(|i| i.kind);
    assert_eq!((kind("FA-9"), kind("TF-1")), (Some(IdKind::Requirement), Some(IdKind::Feature)));
    let found = plan(&sources(), &corrected(), &BTreeSet::new());
    let ids: Vec<(&str, IdKind, Option<&str>)> =
        found.preview.ids.iter().map(|i| (i.id.as_str(), i.kind, i.name.as_deref())).collect();
    use IdKind::{Feature as F, Requirement as R};
    assert_eq!(
        ids,
        [
            ("FA-9", F, Some("Views")),
            ("FA-1", F, Some("Export")),
            ("FA-2", F, Some("Replay")),
            ("TF-1", R, Some("TF-1")),
            ("FA-3", F, Some("Sharing")),
        ]
    );
    assert_eq!(
        found.hld[0].1,
        "# Product\n\n### Views\n\n- **Export.** The user takes a view. See Replay.\n\
         - **Replay.** The user sees a run again.\n  \
         - **TF-1 Speed.** The tool shall replay in one second.\n\
         - **Sharing.** The user sends a view.\n"
    );
    let changed = &found.tickets[0];
    assert_eq!(changed.name, "Export work");
    assert_eq!(changed.description.as_deref(), Some("Does Export, not FA-12."));
    assert_eq!(changed.entries, ["Export", "Replay", "TF-1"]);
    assert_eq!(
        found.specifications[0].1,
        "# Export\n\n**Spec code:** `EXP`\n**Requirements:** TF-1\n**Tickets:** #7\n\n\
         Export states the export. TF-1 limits it.\n"
    );
    let unticketed: Vec<(&str, &str)> =
        found.preview.no_ticket.iter().map(|p| (p.id.as_str(), p.name.as_str())).collect();
    assert_eq!(unticketed, [("FA-3", "Sharing")]);
    assert!(found.preview.unconverted.is_empty());
}

/// HLC-FR-WJMA, HLC-FR-TFGS, HLC-FR-CGTA: the author gives the kind of an ID;
/// an ID with no title or no unique name stays with its reason; an ID that a
/// failed write holds stays too.
#[test]
fn an_id_that_cannot_be_replaced_stays() {
    let [fa9, tf1] = corrected();
    let choice = [Choice { id: "FA-1".into(), kind: IdKind::Requirement }, fa9, tf1];
    let held = BTreeSet::from(["FA-2".to_string()]);
    let found = plan(&sources(), &choice, &held);
    let text = &found.hld[0].1;
    assert!(text.contains("**FA-1 Export.**") && text.contains("<!-- id: FA-2 -->"), "{text}");
    assert!(text.contains("- **Sharing.**") && !text.contains("id: TF-1"), "{text}");
    let reasons: Vec<(&str, &str)> =
        found.preview.unconverted.iter().map(|u| (u.id.as_str(), u.reason)).collect();
    assert_eq!(reasons, [("FA-2", NOT_WRITTEN)]);

    // HLC-FR-DQTE: a hidden ID that stays as a requirement becomes visible.
    let choice = [Choice { id: "FA-2".into(), kind: IdKind::Requirement }];
    let found = plan(&sources(), &choice, &BTreeSet::new());
    let text = &found.hld[0].1;
    assert!(text.contains("- **FA-2 Replay.** The user sees a run again."), "{text}");
    assert!(!text.contains("<!--"), "{text}");
    let files = found.hld.into_iter().map(|(path, text)| (path, Some(text))).collect();
    let index = crate::factory::hld::index::index_of(files, &[]);
    assert_eq!(index.resolve("FA-2").map(|(_, p)| p.title.as_str()), Some("Replay"));

    let mut twice = sources();
    twice.hld[0].1 = Some(
        "## A\n\n- **FA-1 Export.** x\n- **FA-2 Export.** y\n- **FA-4 Export.** z\n\n- **FA-3** The user sends.\n"
            .into(),
    );
    twice.tickets = vec![ticket("t-1", "", &["FA-1", "FA-2", "FA-3", "FA-4"])];
    let found = plan(&twice, &[], &BTreeSet::new());
    let reasons: Vec<(&str, &str)> =
        found.preview.unconverted.iter().map(|u| (u.id.as_str(), u.reason)).collect();
    assert!(reasons.contains(&("FA-3", NO_TITLE)), "{reasons:?}");
    assert!(reasons.iter().any(|(_, reason)| *reason == NAME_TAKEN), "{reasons:?}");
    for (id, _) in &reasons {
        assert!(found.hld.first().is_none_or(|(_, t)| t.contains(id)), "{id} was lost");
    }
}

/// HLC-FR-NVPB, HLI-FR-DNWK: a title that names a feature gets its name, and a
/// `<section> > <title>` name matches also where one part has the title.
#[test]
fn a_name_holds_no_feature_id() {
    let hld = "### Views\n\n- **FA-1 Import.** x\n- **FA-2 Undo of FA-1.** y\n";
    let sources = Sources {
        hld: vec![("docs/HLD.md".into(), Some(hld.into()))],
        components: Vec::new(),
        tickets: vec![ticket("issue-7", "", &["FA-1", "FA-2"])],
        specifications: Vec::new(),
    };
    let found = plan(&sources, &[], &BTreeSet::new());
    assert_eq!(found.preview.tickets[0].after, ["Import", "Undo of Import"]);
    let files = found.hld.into_iter().map(|(path, text)| (path, Some(text))).collect();
    let index = crate::factory::hld::index::index_of(files, &[]);
    for name in ["Undo of Import", "Views > Import"] {
        assert!(index.resolve(name).is_some(), "{name}");
    }
}

/// HLC-FR-RKXV, HLC-FR-YSNH, HLC-FR-CGTA, HLC-FR-JEWO: a preview writes
/// nothing; an apply refuses a stale preview; an apply keeps each link and
/// leaves no feature ID in the tickets, the specifications, or the HLD.
#[test]
fn an_apply_converts_the_project_and_keeps_each_link() {
    let h = Harness::new();
    let plan_text = json!({ "version": 3, "name": "Plan", "items": [
        { "id": "f1", "kind": "feature", "name": "F1", "hld": ["FA-1", "TF-1"] }
    ] })
    .to_string();
    h.write("docs/HLD.md", HLD);
    h.write("specifications/core/EXP-export.md", SPECIFICATION);
    h.write(".synthesis/plan.flow", &plan_text);
    h.save_delivery_settings(&DeliverySettings {
        source: DeliverySourceChoice::plan(),
        ..DeliverySettings::default()
    });
    let app = h.handle();
    let held = |path: &str| h.root().read_text(path).unwrap();

    // FA-2 has no link in this plan and its text states a `shall`, but its
    // hidden comment makes it a feature ID (HLC-FR-WJMA).
    let choices = corrected();
    let preview = preview_impl(&app, &BUFFER, &choices).unwrap();
    assert_eq!(held("docs/HLD.md"), HLD);
    assert_eq!(held(".synthesis/plan.flow"), plan_text);
    assert_eq!(held("specifications/core/EXP-export.md"), SPECIFICATION);

    let stale = apply_impl(&app, &BUFFER, &choices, &[], "other").unwrap_err();
    assert_eq!(stale.code, ERR_CONVERSION_CHANGED);

    let rejected = vec!["FA-3".to_string()];
    let result = apply_impl(&app, &BUFFER, &choices, &rejected, &preview.basis).unwrap();
    assert!(result.failures.is_empty() && result.unconverted.is_empty());
    assert_eq!((result.tickets, result.specifications, result.hld_files), (1, 1, 1));
    for path in ["docs/HLD.md", ".synthesis/plan.flow", "specifications/core/EXP-export.md"] {
        let text = held(path);
        assert!(!text.contains("FA-") && !text.contains("<!--"), "{path}: {text}");
        assert!(text.contains("TF-1"), "{path}: {text}");
    }
    let stored = store::load(&h.root().synthesis_root()).unwrap();
    assert_eq!(stored.decision("Sharing"), Some(PartDecision::Gap));
    let gaps = load_gaps_impl(&app, &BUFFER, &PlanFacts).unwrap();
    assert_eq!(gaps.unplanned, ["Sharing"]);
    assert!(gaps.unknown_citations.is_empty() && gaps.changed_since_planned.is_empty());
    let linked: Vec<&str> = gaps.linked.iter().map(|l| l.feature_id.as_str()).collect();
    assert_eq!(linked, ["Export", "TF-1"]);
}
