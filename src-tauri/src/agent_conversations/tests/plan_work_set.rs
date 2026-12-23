//! The plan-work set that every turn on every target is offered, and the
//! section of the ten prompts that describes it (`CVL-conversation-loop.md`
//! CVL-FR-HDQY, CVL-FR-NPZB, CVL-FR-QMFS, CVL-FR-TWEX).
//!
//! One part of `../tests/mod.rs`, which holds the harness.

use std::collections::BTreeSet;

use super::plan_chaining::plan_project;
use super::*;
use crate::comments::{DiscussionTarget, FactorySlot, FactorySurface, Opening, Stamp};

const STREAM: &str = "pw-stream";
const CHANGE: &str = "add-auth";
const DOCUMENT_ID: &str = "doc-0000000000000000000000000000c0de";

/// The heading that opens the section of the prompts.
pub(super) const SECTION_HEADING: &str = "## Plan work and the HLD";

/// CVL-FR-RWQB: the plan tools, in the order of `plan_tools_for_turn`.
const PLAN: [&str; 5] = [
    "list_plan_issues",
    "search_plan_issues",
    "read_plan_issue",
    "list_plan_milestones",
    "propose_plan_changes",
];

/// The part of `template` from the heading of the plan-work section to the next
/// heading of the same level, or to the end of the text.
pub(super) fn plan_work_section(template: &str) -> &str {
    let start =
        template.find(SECTION_HEADING).unwrap_or_else(|| panic!("no `{SECTION_HEADING}` section"));
    let rest = &template[start + SECTION_HEADING.len()..];
    let end = rest.find("\n## ").map_or(template.len(), |at| start + SECTION_HEADING.len() + at);
    &template[start..end]
}

/// `template` without the plan-work section. CVL-FR-05 keeps every other part of
/// a prompt free of tool names.
pub(super) fn without_plan_work_section(template: &str) -> String {
    let section = plan_work_section(template);
    template.replacen(section, "", 1)
}

/// One turn to start: the label of its target, the origin, and the comment that
/// addresses the agent.
struct Target {
    what: String,
    origin: ConversationOrigin,
    trigger: String,
    factory: bool,
}

fn target_of(what: &str, thread: &Discussion) -> Target {
    Target {
        what: what.to_string(),
        origin: ConversationOrigin::of(thread),
        trigger: thread.comments[0].id.clone(),
        factory: false,
    }
}

fn discussion_on(h: &Harness, target: &DiscussionTarget) -> Discussion {
    crate::comments::open_discussion_unchecked(
        &h.root(),
        target,
        None,
        "@arch what is missing?".into(),
        Vec::new(),
        &human("ada"),
        "2026-03-01T10:00:00Z",
    )
    .expect("a discussion")
}

/// A stream working copy that holds one OpenSpec change, registered for the
/// turn builders.
fn working_copy() -> tempfile::TempDir {
    let dir = tempfile::TempDir::new().expect("tempdir");
    let base = dir.path().join(format!("openspec/changes/{CHANGE}"));
    std::fs::create_dir_all(&base).expect("dirs");
    std::fs::write(base.join("proposal.md"), "## Why\n\nUsers need to log in.\n")
        .expect("proposal");
    crate::change_proposals::set_test_stream(
        STREAM,
        "Auth stream",
        crate::fs::RootFs::for_root(dir.path()),
    );
    dir
}

/// How many turns [`targets`] makes: a fragment and a whole discussion of a
/// file, a draft, a note, an OpenSpec change, the Map, a document, and each
/// Factory surface.
const TURNS: usize = 7 + FactorySurface::ALL.len();

/// One turn of each target of a conversation.
fn targets(h: &Harness) -> Vec<Target> {
    let mut all = Vec::new();
    let file_fragment = h.seed_artifact_thread("spec.md", "Some artifact source here.");
    all.push(target_of("a fragment of a file", &file_fragment));
    let file = discussion_on(h, &DiscussionTarget::Artifact { artifact_id: "spec.md".into() });
    all.push(target_of("a file", &file));
    let (_, draft) = seed_discussion(h, &["@arch what now?"]);
    all.push(target_of("a draft", &draft));
    let (note_id, note) =
        seed_note_discussion(h, crate::notes::NoteScope::Project, "a project note", "@arch so?");
    let trigger =
        crate::comments::note_discussion_of(&h.root(), &note_id).expect("a note").comments[0]
            .id
            .clone();
    all.push(Target { what: "a note".into(), origin: note, trigger, factory: false });
    let change = discussion_on(
        h,
        &DiscussionTarget::Change { stream_id: STREAM.into(), change: CHANGE.into() },
    );
    all.push(target_of("an OpenSpec change", &change));
    let map = crate::comments::open_map_discussion_in(
        &h.root(),
        None,
        Opening {
            body: "@arch what is missing?".into(),
            attachments: Vec::new(),
            spoken_original: None,
        },
        Stamp { by: &human("ada"), at: "2026-03-01T10:00:00Z" },
    )
    .expect("a Map thread")
    .discussion;
    all.push(target_of("the Map", &map));
    crate::documents::set_test_document(
        DOCUMENT_ID,
        Ok(crate::documents::ReferenceText {
            name: "manual.md".into(),
            text: "# Manual\n\nThe device restarts.\n".into(),
        }),
    );
    let document =
        discussion_on(h, &DiscussionTarget::Document { document_id: DOCUMENT_ID.into() });
    all.push(target_of("a document", &document));
    for surface in FactorySurface::ALL {
        // FDS-FR-WLNJ: a surface of one item or one run takes a subject.
        let subject = (!surface.has_no_subject()).then(|| "t1".to_string());
        let thread = discussion_on(h, &DiscussionTarget::Factory { surface, subject });
        let mut factory = target_of(&format!("the {surface:?} surface"), &thread);
        factory.factory = true;
        all.push(factory);
    }
    assert_eq!(all.len(), TURNS);
    all
}

/// The names of the tools of the one turn that `target` starts, in the order
/// the request carries them.
fn offered(h: &Harness, target: &Target) -> Vec<String> {
    let before = h.seam.requests().len();
    let turn = h.dispatch("arch", target.origin.clone(), &target.trigger).expect("dispatch");
    wait_for_terminal(h, &turn.id);
    let request = h.seam.requests().into_iter().nth(before).expect("the request of the turn").0;
    request.tools.iter().map(|t| t.name.to_string()).collect()
}

/// CVL-FR-HDQY: what `names` of a turn on `target` holds of the plan-work set,
/// where the plan tools are `with_plan`.
fn assert_plan_work_set(target: &Target, names: &[String], with_plan: bool) {
    let what = &target.what;
    let unique: BTreeSet<&String> = names.iter().collect();
    assert_eq!(unique.len(), names.len(), "{what}: a tool is offered twice: {names:?}");
    // CVL-FR-HDQY: a turn on an OpenSpec change has `propose_new_openspec_change`
    // in place of `propose_new_change`.
    let change = target.origin.is_change();
    let draft_tool = "propose_new_change";
    for name in ["read_file", "read_hld_feature", "list_hld_features", "list_specifications"] {
        assert!(names.iter().any(|n| n == name), "{what}: {name} is missing from {names:?}");
    }
    assert_eq!(
        names.iter().any(|n| n == draft_tool),
        !change,
        "{what}: {draft_tool} is offered or withheld against the target: {names:?}",
    );
    assert_eq!(
        names.iter().any(|n| n == crate::tools::propose_new_change::NAME),
        change,
        "{what}: the split tool of an OpenSpec change is offered or withheld against the target: {names:?}",
    );
    for name in PLAN {
        assert_eq!(
            names.iter().any(|n| n == name),
            with_plan,
            "{what}: {name} is offered or withheld against the delivery source: {names:?}",
        );
    }
    // The order: the plan tools, then the rest of the set. A Factory turn ends
    // with `read_file` too, and no other tool follows the set (no MCP tool is
    // ready in this project).
    let mut tail: Vec<&str> = Vec::new();
    if with_plan {
        tail.extend(PLAN);
    }
    if target.factory {
        tail.push("read_file");
    }
    tail.extend(["read_hld_feature", "list_hld_features", "list_specifications"]);
    if !change {
        tail.push(draft_tool);
    }
    let ends: Vec<&str> = names.iter().rev().take(tail.len()).rev().map(String::as_str).collect();
    assert_eq!(ends, tail, "{what}: the plan-work set is not last, in order: {names:?}");
}

// CVL-FR-HDQY, CVL-FR-ETSC, FTL-FR-OOUJ, FTL-FR-VMCA, PND-FR-YFES: a turn on
// every target (a file, a draft, a note, an OpenSpec change, the Map, a
// document, and every Factory surface) is offered `read_file`,
// `read_hld_feature`, `list_hld_features`, `list_specifications`, and `propose_new_change`, last and
// in order, and none of them twice. A turn on an OpenSpec change is offered
// `propose_new_openspec_change` and not `propose_new_change`. No plan tool is offered where the delivery
// source does not allow them.
#[test]
fn a_turn_on_every_target_is_offered_the_plan_work_set() {
    let h = Harness::new((0..TURNS).map(|_| Ok("ok".into())).collect());
    h.mount();
    h.create_agent("arch", "");
    let _working_copy = working_copy();
    for target in targets(&h) {
        let names = offered(&h, &target);
        assert_plan_work_set(&target, &names, false);
    }
}

// CVL-FR-HDQY, CVL-FR-RWQB, CVL-FR-VLIN: where the delivery source allows the
// plan tools, a turn on every target is offered the five plan tools before the
// rest of the plan-work set.
#[test]
fn a_turn_on_every_target_with_a_plan_is_offered_the_plan_tools_and_the_plan_work_set() {
    let replies = (0..TURNS).map(|_| Ok(ScriptedReply::answer(said("ok")))).collect();
    let h = plan_project(replies);
    let _working_copy = working_copy();
    for target in targets(&h) {
        let names = offered(&h, &target);
        assert_plan_work_set(&target, &names, true);
    }
}

/// Every template that a turn is answered under, by name.
fn templates() -> [(&'static str, &'static str); 10] {
    [
        ("comment.md", COMMENT_PROMPT_TEMPLATE),
        ("discuss-artifact.md", DISCUSS_ARTIFACT_PROMPT_TEMPLATE),
        ("discuss-draft.md", DISCUSS_DRAFT_PROMPT_TEMPLATE),
        ("discuss-note.md", DISCUSS_NOTE_PROMPT_TEMPLATE),
        ("discuss-change.md", DISCUSS_CHANGE_PROMPT_TEMPLATE),
        ("discuss-document.md", DISCUSS_DOCUMENT_PROMPT_TEMPLATE),
        ("discuss-map.md", DISCUSS_MAP_PROMPT_TEMPLATE),
        ("factory-floor.md", crate::factory::discussions::prompt_template(FactorySlot::Floor)),
        (
            "factory-planning.md",
            crate::factory::discussions::prompt_template(FactorySlot::Planning),
        ),
        (
            "factory-reconcile.md",
            crate::factory::discussions::prompt_template(FactorySlot::Reconcile),
        ),
    ]
}

// CVL-FR-NPZB, CVL-FR-QMFS, CVL-FR-TWEX, CVL-FR-YPIX: each of the ten prompts has one
// section "Plan work and the HLD" that names each tool of the plan-work set,
// tells the agent to say that it could not read or change the plan where the
// plan tools are absent, and describes both ways: from the HLD to a new plan
// and from an existing plan to the HLD. The section is the same in all ten
// prompts, byte for byte.
#[test]
fn each_prompt_describes_the_plan_work_and_the_ten_agree_on_the_words() {
    let all = templates();
    let reference = plan_work_section(all[0].1);
    for (name, template) in all {
        assert_eq!(template.matches(SECTION_HEADING).count(), 1, "{name}: one section");
        let section = plan_work_section(template);
        for tool in [
            "read_file",
            "list_hld_features",
            "list_specifications",
            "read_hld_feature",
            "list_plan_issues",
            "search_plan_issues",
            "read_plan_issue",
            "list_plan_milestones",
            "propose_plan_changes",
            "propose_new_change",
        ] {
            assert!(section.contains(&format!("`{tool}`")), "{name} does not name {tool}");
        }
        assert!(section.contains("start as `new_change` rows, usually one or two"), "{name}");
        for heading in ["### From the HLD to a new plan", "### From an existing plan to the HLD"] {
            assert!(section.contains(heading), "{name} lacks the heading {heading}");
        }
        assert!(
            section.contains("say that you could not read or change the plan"),
            "{name} does not say what to tell the author where the plan tools are absent",
        );
        assert!(section.contains("`modify_issue`"), "{name} does not name modify_issue");
        // CVL-FR-RJTB, CVL-FR-XVTC: new and open items are compared with what is
        // built.
        for part in [
            "Plan only the part that they do not state",
            "Compare each open issue with the specifications",
            "a `modify_issue` row that closes it",
            "reduces its body to the work that remains",
        ] {
            assert!(section.contains(part), "{name}: {part}");
        }
        assert_eq!(section, reference, "{name}: the section differs from comment.md");
    }
}

// CVL-FR-NPZB, CVL-FR-03: the ten templates are every prompt that a turn can be
// answered under: the template of each origin kind, and of each Factory slot,
// is one of them.
#[test]
fn every_origin_kind_is_answered_under_one_of_the_ten_prompts() {
    let known: Vec<&str> = templates().into_iter().map(|(_, template)| template).collect();
    let kinds = [
        OriginKind::ArtifactComment,
        OriginKind::ArtifactDiscussion,
        OriginKind::DraftComment,
        OriginKind::DraftDiscussion,
        OriginKind::NoteDiscussion,
        OriginKind::MapDiscussion,
        OriginKind::ChangeComment,
        OriginKind::ChangeDiscussion,
        OriginKind::DocumentComment,
        OriginKind::DocumentDiscussion,
        OriginKind::FactoryDiscussion(FactorySlot::Floor),
        OriginKind::FactoryDiscussion(FactorySlot::Planning),
        OriginKind::FactoryDiscussion(FactorySlot::Reconcile),
    ];
    for kind in kinds {
        let template = prompt_template(kind);
        assert!(known.contains(&template), "{kind:?} has a template outside the ten");
        assert!(template.contains(SECTION_HEADING), "{kind:?} has no plan-work section");
    }
}
