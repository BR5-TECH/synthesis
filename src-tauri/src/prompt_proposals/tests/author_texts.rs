//! An act of the author that changes several files (PCP-FR-TFQW), through the answers to
//! a drift check.

#![cfg(unix)]

use crate::factory::drift::deciding::GivenAnswer;
use crate::factory::drift::model::{DifferenceState as S, HldEdit};
use crate::factory::drift::tests_deciding::{difference, edit, World, HLD, TEXT};
use crate::logging::BUFFER;
use crate::prompt_proposals::{list_proposals_impl, PromptProposalState};

// PCP-FR-TFQW, DRF-FR-FGMR: each file of a call gets a proposal of its own, and a file
// that can not be written takes the other ones back. A text can stand in a diagram.
#[test]
fn a_call_writes_each_of_its_files_or_none() {
    use crate::fs::permission_probe::{skip_without_enforcement, Injection};
    use std::os::unix::fs::PermissionsExt;
    const OTHER: &str = "plans/HLD.md";
    const DIAGRAM: &str =
        "# Plan\n\n```mermaid\nflowchart TD\n  a[It waits.] --> b[It stops.]\n```\n";
    let both = |id: &str, from: &str, to: &str| {
        difference(id, vec![edit(from, to), HldEdit { path: OTHER.into(), ..edit(from, to) }])
    };
    let w = World::new(vec![
        both("d1", "It waits.", "It waits for you."),
        both("d2", "It stops.", "It ends."),
        difference("d3", Vec::new()),
    ]);
    w.h.write(OTHER, DIAGRAM);
    let settings = crate::factory::settings::FactorySettings {
        hld_paths: Some(vec![HLD.into(), OTHER.into()]),
        ..Default::default()
    };
    crate::factory::settings::set_settings_impl(&w.app(), &BUFFER, settings).unwrap();
    let other = || w.h.root().read_text(OTHER).unwrap();
    let states = |path: &str| -> Vec<PromptProposalState> {
        list_proposals_impl(&w.h.machine_store(), path).iter().map(|p| p.state).collect()
    };

    assert_eq!(w.decide(&[("d1", GivenAnswer::Built)]), ["applied"]);
    let after = |text: &str| text.replace("It waits.", "It waits for you.");
    assert_eq!((w.hld(), other()), (after(TEXT), after(DIAGRAM)));
    let one = [PromptProposalState::Accepted];
    assert_eq!((states(HLD), states(OTHER)), (one.to_vec(), one.to_vec()));

    if skip_without_enforcement("a_call_writes_each_of_its_files_or_none", Injection::Write) {
        return;
    }
    let folder = w.h.dir.path().join("plans");
    let restore = std::fs::metadata(&folder).unwrap().permissions();
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o500)).unwrap();
    let results = w.decide(&[("d2", GivenAnswer::Built), ("d3", GivenAnswer::Keep)]);
    std::fs::set_permissions(&folder, restore).unwrap();
    assert_eq!(results, ["hld_not_written", "applied"]);
    assert_eq!((w.hld(), other()), (after(TEXT), after(DIAGRAM)), "the first file is as before");
    assert_eq!((states(HLD), states(OTHER)), (one.to_vec(), one.to_vec()), "none is open");
    assert_eq!(w.states(), [S::Decided, S::Open, S::Kept]);
}
