//! The tests of the document tools on a factory turn
//! (`PPC-propose-prompt-changes-tool.md` PPC-FR-07, PPC-FR-XQMG, PPC-FR-FVNI,
//! PPC-FR-DKUP, PPC-FR-TOFM, PPC-FR-WJHB; `PDM-propose-diagram-changes-tool.md` PDM-FR-LJGN,
//! PDM-FR-TPYC).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use rig::tool::PortableTool;
use serde_json::json;
use tauri::Manager;

use crate::agent_conversations::{ConversationOrigin, OwnedRoots};
use crate::comments::{Attachment, Comment, DiscussionTarget, FactorySurface, Participant};
use crate::delivery::github::tests::fake::Harness;
use crate::factory::orchestrator::tests_fake::flow_harness;
use crate::logging::BUFFER;
use crate::prompt_proposals::pending_for;
use crate::tools::propose_diagram_changes::ProposeDiagramChangesTool;
use crate::tools::propose_prompt_changes::{
    ProposePromptChangesTool, NOT_AN_HLD_FILE, PROPOSAL_DOCUMENT_COUNT, PROPOSAL_DOCUMENT_TWICE,
    PROPOSAL_NOT_ONE_FORM, PROPOSAL_TEXT_NOT_FOUND,
};
use crate::tools::tests::block_on;

const HLD: &str = "docs/HLD.md";
const DOC: &str = "README.md";
const PROMPT: &str = "prompts/review.md";
const DESIGN: &str = "docs/system.calm.json";
const CODE: &str = "src/main.rs";
const SPOKEN: &str = "It is out of date. <spoken>It is out of date.</spoken>";
const CALM: &str = "{ \"nodes\": [] }\n";
const CALM_NEW: &str = "{ \"nodes\": [{ \"unique-id\": \"api\", \"node-type\": \"service\", \"name\": \"API\", \"description\": \"D.\" }] }\n";

/// One project, one turn, and whether the turn ended on a proposal.
struct Turn {
    h: Harness,
    origin: ConversationOrigin,
    proposed: Arc<AtomicBool>,
}

impl Turn {
    /// A turn on `surface` in a project that holds one file of each kind.
    fn on(surface: FactorySurface) -> Turn {
        let h = flow_harness();
        for (path, name) in [(HLD, "HLD"), (DOC, "Readme"), (PROMPT, "Review")] {
            h.write(path, &format!("# {name}\n\n```mermaid\nflowchart TD\n  A --> B\n```\n"));
        }
        h.write(DESIGN, CALM);
        h.write(CODE, "fn main() {}\n");
        h.write(
            ".synthesis/library.toml",
            "[assignments.\"README.md\"]\ntype = \"doc\"\nscope = \"file\"\n\
             [assignments.\"prompts/review.md\"]\ntype = \"prompt\"\nscope = \"file\"\n",
        );
        // TLC-FR-13: the tools answer from the mounted project.
        h.app.manage(crate::bm25_index::Bm25Indexer::default());
        h.app.state::<crate::bm25_index::Bm25Indexer>().mount(&h.root());
        let target = DiscussionTarget::Factory { surface, subject: None };
        let thread = crate::factory::discussions::open_impl(&h.handle(), &BUFFER, &target).unwrap();
        Turn { h, origin: ConversationOrigin::of(&thread), proposed: Arc::default() }
    }

    /// Call `propose_prompt_changes`: the ids of the proposals, or the refusal.
    fn text(&self, mut args: serde_json::Value) -> Result<Vec<String>, String> {
        args["rationale"] = json!(SPOKEN);
        let tool = ProposePromptChangesTool::new(
            self.h.handle(),
            OwnedRoots::new(self.h.root(), self.h.machine_store()),
            self.origin.clone(),
            agent(),
            self.proposed.clone(),
        );
        let out = block_on(tool.call(serde_json::from_value(args).unwrap()));
        let out = out.map_err(|refusal| refusal.to_string())?;
        Ok(if out.proposal_ids.is_empty() { vec![out.proposal_id] } else { out.proposal_ids })
    }

    /// Call `propose_diagram_changes` on the one diagram of `path`.
    fn diagram(&self, path: &str) -> Result<(), String> {
        let (before, after) = match path == DESIGN {
            true => (CALM, CALM_NEW),
            false => ("flowchart TD\n  A --> B", "flowchart TD\n  A --> C"),
        };
        let args = json!({
            "path": path, "rationale": SPOKEN, "diagrams": [{ "before": before, "after": after, "title": "The new way" }],
        });
        let tool = ProposeDiagramChangesTool::new(
            self.h.handle(),
            OwnedRoots::new(self.h.root(), self.h.machine_store()),
            self.origin.clone(),
            agent(),
            self.proposed.clone(),
        );
        let out = block_on(tool.call(serde_json::from_value(args).unwrap()));
        out.map(|_| ()).map_err(|refusal| refusal.to_string())
    }

    fn comments(&self) -> Vec<Comment> {
        let store = self.h.machine_store();
        let id = self.origin.discussion_id();
        crate::comments::locate_discussion_of(&store, &self.origin.target, id).unwrap().comments
    }

    fn open(&self, path: &str) -> bool {
        pending_for(&self.h.machine_store(), path).is_some()
    }
}

fn agent() -> Participant {
    Participant::Agent { agent_id: "a1".into(), handle: "foreman".into(), model: None, title: None }
}

fn heading(path: &str, before: &str) -> serde_json::Value {
    json!({ "path": path, "hunks": [{ "before": before, "after": format!("{before} (new)") }] })
}

// PPC-FR-07, PPC-FR-XQMG, PPC-FR-FVNI, PDM-FR-LJGN, PDM-FR-TPYC, CVL-FR-PWEK:
// the Dashboard conversation reaches each prompt and each project document, and
// the diagram tool each Architecture file too. Another surface reaches the HLD
// files alone. The proposal is recorded against the file that `path` names, with
// one comment in the discussion of the turn, and a refused call records nothing.
#[test]
fn each_surface_reaches_its_files() {
    let other = Some(NOT_AN_HLD_FILE);
    let not_a_document = Some("a Prompt file or a project document");
    for (surface, path, heading_text, text_refusal, diagram_refusal) in [
        (FactorySurface::Floor, HLD, "# HLD", None, None),
        (FactorySurface::Floor, DOC, "# Readme", None, None),
        (FactorySurface::Floor, PROMPT, "# Review", None, None),
        (FactorySurface::Floor, DESIGN, "nodes", Some("is an architecture file"), None),
        (FactorySurface::Floor, CODE, "main", not_a_document, not_a_document),
        (FactorySurface::Roadmap, HLD, "# HLD", None, None),
        (FactorySurface::Roadmap, DOC, "# Readme", other, other),
        (FactorySurface::Roadmap, PROMPT, "# Review", other, other),
        (FactorySurface::Roadmap, DESIGN, "nodes", other, other),
    ] {
        for diagram in [false, true] {
            let name = format!("{surface:?} {path} diagram: {diagram}");
            let turn = Turn::on(surface);
            let before = turn.comments().len();
            let (outcome, refusal) = match diagram {
                true => (turn.diagram(path), diagram_refusal),
                false => (turn.text(heading(path, heading_text)).map(|_| ()), text_refusal),
            };
            match refusal {
                None => assert_eq!(outcome, Ok(()), "{name}"),
                Some(words) => {
                    let refused = outcome.expect_err(&name);
                    assert!(refused.contains(words), "{name}: {refused}");
                }
            }
            assert_eq!(turn.open(path), refusal.is_none(), "{name}");
            assert_eq!(turn.comments().len(), before + usize::from(refusal.is_none()), "{name}");
            assert_eq!(turn.proposed.load(Ordering::SeqCst), refusal.is_none(), "{name}");
        }
    }
    // An update reaches the same files as a new proposal.
    let added = json!({ "action": "add", "after_text": "# Readme", "after": " (new)" });
    let update = Turn::on(FactorySurface::Roadmap).text(json!({ "path": DOC, "updates": [added] }));
    assert_eq!(update.unwrap_err(), NOT_AN_HLD_FILE);
}

// PPC-FR-FVNI, RCN-FR-RXQO, PDM-FR-LJGN: the proposal of a reconcile turn is an
// `hld_hunk` finding, of the text tool and of the diagram tool, and the proposal
// of the Dashboard conversation is none. An update changes the open proposal of
// the file and adds no finding.
#[test]
fn a_proposal_of_a_reconcile_turn_is_a_finding() {
    for (surface, count) in [(FactorySurface::Reconcile, 1), (FactorySurface::Floor, 0)] {
        for diagram in [false, true] {
            let turn = Turn::on(surface);
            if diagram {
                turn.diagram(HLD).unwrap();
            } else {
                turn.text(heading(HLD, "# HLD")).unwrap();
            }
            let open = pending_for(&turn.h.machine_store(), HLD).unwrap().id;
            if diagram {
                // PDM-FR-EYPN: the title of the edit is stored.
                let held = crate::prompt_proposals::load_hunks_impl(
                    &turn.h.root(),
                    &turn.h.machine_store(),
                    &open,
                );
                assert_eq!(held.unwrap().hunks[0].title.as_deref(), Some("The new way"));
            }
            let added =
                json!({ "action": "add", "after_text": "```\n", "after": "\nThe design.\n" });
            let updated = turn.text(json!({ "path": HLD, "updates": [added] })).unwrap();
            assert_eq!(updated, std::slice::from_ref(&open));
            let listed = crate::factory::reconcile::list_impl(&turn.h.handle(), &BUFFER).unwrap();
            let of: Vec<String> = listed
                .findings
                .iter()
                .map(|f| f.proposal_ref.as_ref().unwrap().proposal_id.clone())
                .collect();
            assert_eq!(of, vec![open; count], "{surface:?} diagram: {diagram}");
        }
    }
}

// PPC-FR-DKUP, PPC-FR-TOFM: one call proposes to several files with one comment
// that carries the proposals in the given order. One entry that is refused
// refuses the call and is named by its path, and nothing is recorded. Another
// surface takes no `documents`.
#[test]
fn a_call_with_documents_is_all_or_nothing() {
    let both = || vec![heading(DOC, "# Readme"), heading(HLD, "# HLD")];
    let documents = |entries: Vec<serde_json::Value>| json!({ "documents": entries });
    let mut mixed = documents(both());
    let alias = "docs//HLD.md";
    let alias_refused = format!("`{alias}`: ");
    mixed["content"] = json!("x");
    let lost = format!("`{HLD}`: Edit 1 of 1: {PROPOSAL_TEXT_NOT_FOUND}");
    let code = format!("`{CODE}`: ");
    for (name, surface, args, words) in [
        (
            "one file",
            FactorySurface::Floor,
            documents(both()[..1].to_vec()),
            PROPOSAL_DOCUMENT_COUNT,
        ),
        (
            "six files",
            FactorySurface::Floor,
            documents([both(), both(), both()].concat()),
            PROPOSAL_DOCUMENT_COUNT,
        ),
        (
            "a file twice",
            FactorySurface::Floor,
            documents(vec![heading(DOC, "# Readme"); 2]),
            PROPOSAL_DOCUMENT_TWICE,
        ),
        (
            "a second name of a file",
            FactorySurface::Floor,
            documents(vec![heading(HLD, "# HLD"), heading(alias, "# HLD")]),
            alias_refused.as_str(),
        ),
        ("two forms", FactorySurface::Floor, mixed, PROPOSAL_NOT_ONE_FORM),
        (
            "text that is lost",
            FactorySurface::Floor,
            documents(vec![heading(DOC, "# Readme"), heading(HLD, "# Nothing")]),
            lost.as_str(),
        ),
        (
            "a file of code",
            FactorySurface::Floor,
            documents(vec![heading(DOC, "# Readme"), heading(CODE, "main")]),
            code.as_str(),
        ),
        ("another surface", FactorySurface::Roadmap, documents(both()), PROPOSAL_NOT_ONE_FORM),
    ] {
        let turn = Turn::on(surface);
        let before = turn.comments().len();
        let refused = turn.text(args).expect_err(name);
        assert!(refused.starts_with(words), "{name}: {refused}");
        assert!(!turn.open(DOC) && !turn.open(HLD), "{name}");
        assert_eq!(turn.comments().len(), before, "{name}");
        assert!(!turn.proposed.load(Ordering::SeqCst), "{name}");
    }

    let turn = Turn::on(FactorySurface::Floor);
    let before = turn.comments().len();
    let ids = turn.text(documents(both())).unwrap();
    let comments = turn.comments();
    assert_eq!(comments.len(), before + 1);
    let carried: Vec<(String, String)> = comments
        .last()
        .unwrap()
        .attachments
        .iter()
        .map(|a| match a {
            Attachment::PromptProposal { proposal_id, path, .. } => {
                (proposal_id.clone(), path.clone())
            }
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(carried, [(ids[0].clone(), DOC.into()), (ids[1].clone(), HLD.into())]);
    assert!(turn.proposed.load(Ordering::SeqCst));
}

// PPC-FR-WJHB, PPC-FR-DKUP, PPC-FR-RSDW: one call holds the text and the
// diagrams of a file, in one file or in several, and the author gets one
// proposal in the order of the file. A diagram that is refused names its place
// among the diagram edits, and nothing is recorded.
#[test]
fn text_and_diagrams_of_a_file_are_one_proposal() {
    const OLD: &str = "flowchart TD\n  A --> B";
    const NEW: &str = "flowchart TD\n  A --> C";
    let drawing = |before: &str, after: &str| json!([{ "before": before, "after": after }]);
    let text = json!([
        { "before": "# HLD", "after": "# Design" },
        { "before": "The end.", "after": "The last line." },
    ]);
    let both = |after: &str| json!({ "path": HLD, "hunks": text, "diagrams": drawing(OLD, after) });
    let on_floor = || {
        let turn = Turn::on(FactorySurface::Floor);
        turn.h.write(HLD, &format!("# HLD\n\n```mermaid\n{OLD}\n```\n\nThe end.\n"));
        turn
    };
    let kinds = |turn: &Turn, id: &str| -> Vec<bool> {
        let held =
            crate::prompt_proposals::load_hunks_impl(&turn.h.root(), &turn.h.machine_store(), id)
                .unwrap();
        held.hunks.iter().map(|hunk| hunk.diagram).collect()
    };

    let turn = on_floor();
    let ids = turn.text(both(NEW)).unwrap();
    assert_eq!(kinds(&turn, &ids[0]), [false, true, false]);

    let turn = on_floor();
    let design = json!({ "path": DESIGN, "diagrams": drawing(CALM, CALM_NEW) });
    let ids = turn.text(json!({ "documents": [both(NEW), design] })).unwrap();
    assert_eq!(kinds(&turn, &ids[0]), [false, true, false]);
    assert_eq!(kinds(&turn, &ids[1]), [true]);

    let lost = json!({ "path": HLD, "hunks": text, "diagrams": drawing("flowchart LR", NEW) });
    let mut two_forms = both(NEW);
    two_forms["content"] = json!("x");
    for (name, args, words) in [
        ("a source that does not parse", both("flowchart TD\n  A --"), "Diagram edit 1 of 1: "),
        ("a source that the file does not hold", lost.clone(), "Diagram edit 1 of 1: "),
        (
            "the same in one of two files",
            json!({ "documents": [heading(DOC, "# Readme"), lost] }),
            "`docs/HLD.md`: Diagram edit 1 of 1: ",
        ),
        ("two forms", two_forms, PROPOSAL_NOT_ONE_FORM),
        (
            "text of an architecture file",
            json!({ "path": DESIGN, "hunks": text, "diagrams": drawing(CALM, CALM_NEW) }),
            "`docs/system.calm.json` is an architecture file",
        ),
    ] {
        let turn = on_floor();
        let refused = turn.text(args).expect_err(name);
        assert!(refused.starts_with(words), "{name}: {refused}");
        assert!(!turn.open(HLD) && !turn.open(DOC) && !turn.open(DESIGN), "{name}");
        assert!(!turn.proposed.load(Ordering::SeqCst), "{name}");
    }
}
