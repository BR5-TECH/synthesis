//! The words of the agent-facing prompts and built-in skills
//! (`PVC-product-vocabulary.md` PVC-FR-CUAT, `CVL-conversation-loop.md`
//! CVL-FR-WQPN).
//!
//! A model reads the instruction text of a file, so the checks read the same
//! text: the authoring comments are gone. Identifiers stay as they are
//! (PVC-FR-ODXM), so a word in backticks, a material tag, and a name with an
//! underscore are not words of the vocabulary.

use super::instruction_text;

/// Every prompt that the application sends to a model or an execution agent.
const PROMPTS: &[(&str, &str)] = &[
    ("agent-card.md", include_str!("../../../resources/prompts/agent-card.md")),
    ("comment.md", include_str!("../../../resources/prompts/comment.md")),
    ("compact.md", include_str!("../../../resources/prompts/compact.md")),
    ("delegation.md", include_str!("../../../resources/prompts/delegation.md")),
    ("discuss-artifact.md", include_str!("../../../resources/prompts/discuss-artifact.md")),
    ("discuss-change.md", include_str!("../../../resources/prompts/discuss-change.md")),
    ("discuss-document.md", include_str!("../../../resources/prompts/discuss-document.md")),
    ("discuss-draft.md", include_str!("../../../resources/prompts/discuss-draft.md")),
    ("discuss-map.md", include_str!("../../../resources/prompts/discuss-map.md")),
    ("discuss-note.md", include_str!("../../../resources/prompts/discuss-note.md")),
    ("factory-floor.md", include_str!("../../../resources/prompts/factory-floor.md")),
    ("factory-planning.md", include_str!("../../../resources/prompts/factory-planning.md")),
    ("factory-reconcile.md", include_str!("../../../resources/prompts/factory-reconcile.md")),
    ("group-advisor.md", include_str!("../../../resources/prompts/group-advisor.md")),
    ("group-classifier.md", include_str!("../../../resources/prompts/group-classifier.md")),
    ("group-meta.md", include_str!("../../../resources/prompts/group-meta.md")),
    ("group-synthesis.md", include_str!("../../../resources/prompts/group-synthesis.md")),
    ("sub-agent.md", include_str!("../../../resources/prompts/sub-agent.md")),
    ("translate-transcript.md", include_str!("../../../resources/prompts/translate-transcript.md")),
    (
        "voice-progress-update.md",
        include_str!("../../../resources/prompts/voice-progress-update.md"),
    ),
    (
        "agent-exec/response-contract.md",
        include_str!("../../../resources/prompts/agent-exec/response-contract.md"),
    ),
    (
        "agent-exec/exchange-contract.md",
        include_str!("../../../resources/prompts/agent-exec/exchange-contract.md"),
    ),
    ("graduation/work.md", include_str!("../../../resources/prompts/graduation/work.md")),
    ("graduation/review.md", include_str!("../../../resources/prompts/graduation/review.md")),
    ("graduation/rebase.md", include_str!("../../../resources/prompts/graduation/rebase.md")),
    ("graduation/refusals.md", include_str!("../../../resources/prompts/graduation/refusals.md")),
    (
        "graduation/merge-work.md",
        include_str!("../../../resources/prompts/graduation/merge-work.md"),
    ),
    (
        "graduation/merge-review.md",
        include_str!("../../../resources/prompts/graduation/merge-review.md"),
    ),
    ("graduation/proof.md", include_str!("../../../resources/prompts/graduation/proof.md")),
    (
        "graduation/maintainer.md",
        include_str!("../../../resources/prompts/graduation/maintainer.md"),
    ),
    (
        "graduation/pr-summary.md",
        include_str!("../../../resources/prompts/graduation/pr-summary.md"),
    ),
    (
        "graduation/openspec-propose.md",
        include_str!("../../../resources/prompts/graduation/openspec-propose.md"),
    ),
    (
        "graduation/openspec-apply.md",
        include_str!("../../../resources/prompts/graduation/openspec-apply.md"),
    ),
    (
        "graduation/openspec-rework.md",
        include_str!("../../../resources/prompts/graduation/openspec-rework.md"),
    ),
];

/// The material forms that hold an internal name (PVC-FR-ODXM). A builder
/// writes the name of a change in the `draft` attribute of an `<artifact>`
/// section. No builder emits a `<draft>` tag, so the check does not skip one.
const TAGS: &[&str] = &["<artifact draft="];

/// `text` without its fence lines. The text of a fenced block is an example
/// that a model copies, so it is prose. Only the fence markers go.
fn unfenced(text: &str) -> String {
    text.lines().filter(|line| !line.trim_start().starts_with("```")).collect::<Vec<_>>().join("\n")
}

/// The words of `text` that use an internal name of PVC-FR-HMJD or
/// PVC-FR-ZQRE. A GitHub draft pull request keeps its GitHub name
/// (PVC-FR-UFTN).
pub(crate) fn internal_words(text: &str) -> Vec<String> {
    let mut prose = String::new();
    // Inline code holds identifiers: tool names, fields, and values.
    for (index, part) in unfenced(text).split('`').enumerate() {
        if index % 2 == 0 {
            prose.push_str(part);
            prose.push(' ');
        }
    }
    let mut prose = prose.to_lowercase();
    for tag in TAGS {
        prose = prose.replace(tag, " ");
    }
    prose = prose.replace("draft pull request", " ");
    prose
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|word| !word.contains('_'))
        .filter(|word| word.starts_with("draft") || word.contains("graduat"))
        .map(str::to_string)
        .collect()
}

/// The description of a tool and every `description` of its parameter schema,
/// at any depth. A model reads each of them (PVC-FR-CUAT).
pub(crate) fn definition_texts(definition: &rig::completion::ToolDefinition) -> Vec<String> {
    fn walk(value: &serde_json::Value, out: &mut Vec<String>) {
        match value {
            serde_json::Value::Object(map) => {
                for (key, child) in map {
                    match child.as_str() {
                        Some(text) if key == "description" => out.push(text.to_string()),
                        _ => walk(child, out),
                    }
                }
            }
            serde_json::Value::Array(items) => items.iter().for_each(|item| walk(item, out)),
            _ => {}
        }
    }
    let mut texts = vec![definition.description.clone()];
    walk(&definition.parameters, &mut texts);
    texts
}

/// The built-in skill files that state how an agent works: every file of every
/// built-in skill, except the reference files of `calm` and `mermaid`, which
/// hold example content, not product words.
fn skill_files() -> Vec<(&'static str, &'static str)> {
    crate::skills::builtin::files()
        .iter()
        .copied()
        .filter(|(path, _)| {
            !path.starts_with("calm/references/") && !path.starts_with("mermaid/references/")
        })
        .collect()
}

// PVC-FR-CUAT, CVL-FR-WQPN: no prompt and no built-in skill calls a change a
// "draft", or an implementation a "graduation", outside its authoring comments
// and its identifiers.
#[test]
fn no_prompt_and_no_skill_uses_an_internal_name_of_the_vocabulary() {
    let skills = skill_files();
    for checked in [
        "roadmap/SKILL.md",
        "a2ui/references/cards.md",
        "hld-design/references/feature-format.md",
        "feature-decomposition/references/feature-body.md",
        "change-requests/references/lifecycle.md",
        "gap-analysis/references/classification.md",
    ] {
        assert!(
            skills.iter().any(|(path, _)| *path == checked),
            "{checked} is checked: {:?}",
            skills.iter().map(|(path, _)| *path).collect::<Vec<_>>(),
        );
    }
    assert!(
        !skills.iter().any(|(path, _)| path.starts_with("calm/references/")
            || path.starts_with("mermaid/references/")),
        "the example references of calm and mermaid are not checked",
    );
    for (name, raw) in PROMPTS.iter().copied().chain(skills) {
        let text = instruction_text(raw);
        // An odd count of inline backticks makes the check read code as prose
        // and prose as code, from the unpaired backtick to the end of the file.
        let ticks = unfenced(&text).matches('`').count();
        assert!(ticks.is_multiple_of(2), "{name} holds {ticks} inline backticks, an odd count");
        let words = internal_words(&text);
        assert!(words.is_empty(), "{name} uses the internal words {words:?}");
    }
}

/// Every Markdown file below `dir` of `root`, by its path relative to the root
/// of `root`, with `/` between the parts.
fn markdown_below(root: &crate::fs::RootFs, dir: &str) -> Vec<String> {
    let mut found = Vec::new();
    for entry in root.list_dir(dir).expect("a readable prompts folder") {
        let path =
            if dir.is_empty() { entry.name.clone() } else { format!("{dir}/{}", entry.name) };
        match entry.kind {
            crate::fs::EntryKind::Dir => found.extend(markdown_below(root, &path)),
            crate::fs::EntryKind::File if path.ends_with(".md") => found.push(path),
            _ => {}
        }
    }
    found
}

// PVC-FR-CUAT: the check reads every prompt under `resources/prompts/`. A
// prompt that is added and not listed would go unchecked.
#[test]
fn the_checked_prompts_are_every_prompt_file() {
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../resources/prompts");
    let root = crate::fs::RootFs::for_root(crate::changes::canonicalize_lenient(&base));
    let mut on_disk = markdown_below(&root, "");
    on_disk.sort();
    let mut listed: Vec<String> = PROMPTS.iter().map(|(name, _)| name.to_string()).collect();
    listed.sort();
    assert_eq!(listed, on_disk);
}

// PVC-FR-CUAT, PVC-FR-UFTN: the check finds an internal word in prose, and
// leaves a word in an identifier, a tag, an authoring comment, and a GitHub
// draft pull request.
#[test]
fn the_vocabulary_check_reads_prose_and_skips_identifiers() {
    assert_eq!(internal_words("Graduate the Draft."), vec!["graduate", "draft"]);
    assert_eq!(internal_words("Drafting goes on."), vec!["drafting"]);
    for clean in [
        "Read `read_draft` and `draft_id`.",
        "The `<draft>` tag is an identifier.",
        "The <artifact draft=\"Login\"> section holds a change.",
        "The field input.draft_name stays.",
        "Open a draft pull request.",
    ] {
        assert!(internal_words(clean).is_empty(), "{clean}");
    }
    // No builder emits a `<draft>` tag, so in prose it is an internal word.
    assert_eq!(internal_words("The <draft> tag holds a change."), vec!["draft"]);
    let commented = instruction_text("<!-- graduation notes -->\nA change.\n");
    assert!(internal_words(&commented).is_empty(), "{commented}");
}

// PVC-FR-CUAT: the text of a fenced block is prose that a model copies, so the
// check reads it. Its fence markers do not change how the text after the block
// is read, and an identifier in backticks inside it stays an identifier.
#[test]
fn the_vocabulary_check_reads_the_prose_of_a_fenced_block() {
    let text = "Answer like this:\n\n```json\n{ \"title\": \"Graduate the draft\" }\n```\n\nThen drafts.\n";
    assert_eq!(internal_words(text), vec!["graduate", "draft", "drafts"]);
    let fenced_code = "```\nCall `read_draft`.\n```\nA change.\n";
    assert!(internal_words(fenced_code).is_empty(), "{fenced_code}");
}

// CVL-FR-WQPN, CVL-FR-MZTK: the draft discussion prompt calls its material a
// change and each proposed hunk an edit, and says that in OpenSpec mode the
// implementation of a change first writes an OpenSpec change.
#[test]
fn the_change_discussion_prompt_names_a_change_its_edits_and_the_openspec_step() {
    let text = instruction_text(include_str!("../../../resources/prompts/discuss-draft.md"));
    for needle in [
        "You are in a discussion about a change.",
        "In OpenSpec mode, the implementation of a change first writes an OpenSpec change.",
        "## What is worth an edit",
        "### Edits to a Mermaid or CALM diagram",
        "offer all the edits of your plan one time",
        "passed to a dedicated agent during implementation",
    ] {
        assert!(text.contains(needle), "discuss-draft.md lacks {needle:?}");
    }
}

// CVL-FR-TSDQ: the draft discussion prompt asks for the target state of the
// change and leaves the method of the work to the implementation agent. The
// checks read whole sentences, so a stray word in another rule cannot satisfy
// them.
#[test]
fn the_change_discussion_prompt_asks_for_the_target_state_and_not_the_method() {
    let text = instruction_text(include_str!("../../../resources/prompts/discuss-draft.md"));
    for (needle, missing) in [
        (
            "A complete prompt states the target state of the feature: the intent, the users and their stories, the functional and non-functional requirements, the scope, and the definition of done.",
            "what a complete change states",
        ),
        (
            "The prompt states what the result must be, not how to make it.",
            "that the change states the result and not the method",
        ),
        (
            "The other agent decides how to do the work",
            "that the method is the implementation agent's decision",
        ),
        (
            "- A definition of done that is missing, or that the other agent cannot check.",
            "that a missing definition of done is material",
        ),
        (
            "- A non-functional requirement that the feature needs",
            "that a missing non-functional requirement is material",
        ),
        (
            "Instructions on how to do the work are also not material: which files or specifications to change, the design, the order of the steps, or the tests to write.",
            "that how-to detail is not material",
        ),
        (
            "When the author wrote such instructions, keep them, but do not add more.",
            "to keep the how-to detail that the author wrote",
        ),
        (
            "state it as a requirement or a constraint, not as a step.",
            "to state a conflict as a requirement or a constraint",
        ),
        (
            "Use the specifications to find decisions and conflicts, not to plan the implementation.",
            "what the specifications are read for",
        ),
        (
            "- A user story that names the user, the action, and the result.",
            "that a user story is an edit worth offering",
        ),
        (
            "Do not make a specification or an implementation plan out of the change",
            "that the change is not an implementation plan",
        ),
    ] {
        assert!(text.contains(needle), "discuss-draft.md does not tell the agent {missing}");
    }
    // The old invitations to name the specifications that the work changes.
    let lower = text.to_lowercase();
    for stale in [
        "specifications of this project that the work will change",
        "a specification that this work must change",
        "names the specifications which this work must change",
        "a use case written so that it names the user",
    ] {
        assert!(!lower.contains(stale), "discuss-draft.md still asks for {stale:?}");
    }
}

// CVL-FR-KQWD: the OpenSpec change discussion prompt asks for the target state
// in the proposal and the deltas, keeps the design and the tasks at the level
// of decisions and work, and leaves the method to the implementer. The checks
// read whole sentences, so a stray word in another rule cannot satisfy them.
#[test]
fn the_openspec_change_discussion_prompt_asks_for_the_target_state_and_not_the_method() {
    let text = instruction_text(include_str!("../../../resources/prompts/discuss-change.md"));
    for (needle, missing) in [
        (
            "`proposal.md` and the files under `specs/` state the target state: the intent, the users and their stories, the scope, and the functional and non-functional requirements, each with scenarios that the implementer can check.",
            "what the proposal and the deltas state",
        ),
        (
            "They state what the result must be, not how to make it.",
            "that the OpenSpec change states the result and not the method",
        ),
        (
            "`design.md` holds only the decisions that the implementer cannot take alone.",
            "what the design holds",
        ),
        (
            "`tasks.md` lists the work that each requirement needs, not steps for each file.",
            "what the tasks list",
        ),
        (
            "The implementer decides how to do the rest of the work.",
            "that the method is the implementer's decision",
        ),
        (
            "A complete OpenSpec change states why it exists and what it changes, gives each requirement it adds, modifies, removes, or renames with its scenarios, records the decisions that the implementer cannot take alone, and lists the tasks that implement it.",
            "that a complete OpenSpec change records only the decisions the implementer cannot take",
        ),
        (
            "- A non-functional requirement that the OpenSpec change needs, for example performance, reliability, security, or accessibility, and does not state.",
            "that a missing non-functional requirement is material",
        ),
        (
            "- A scenario that the implementer cannot check.",
            "that a scenario that cannot be checked is material",
        ),
        (
            "More detail on how to do the work is also not material: files, functions, the order of the steps in a task, or the tests to write.",
            "that how-to detail is not material",
        ),
        (
            "When the author wrote such detail, keep it, but do not add more.",
            "to keep the how-to detail that the author wrote",
        ),
        (
            "When a decision of this project limits the OpenSpec change, state it as a requirement or a constraint, not as a step.",
            "to state a conflict as a requirement or a constraint",
        ),
        (
            "The live OpenSpec specifications are the authority on how the project behaves now",
            "that the live specifications stay the authority",
        ),
        (
            "Use the live specifications to find decisions and conflicts, not to plan the implementation.",
            "what the live specifications are read for",
        ),
    ] {
        assert!(text.contains(needle), "discuss-change.md does not tell the agent {missing}");
    }
}

// PVC-FR-NEXL: the prompt of an OpenSpec change discussion also names a change
// of the Changes panel (the plan row that makes one), and the input of a
// propose, an apply, or a rework run is the prompt of a change. So none of
// these prompts calls the OpenSpec change a bare "change".
#[test]
fn the_openspec_change_prompt_never_calls_its_subject_a_bare_change() {
    let prompts = [
        ("discuss-change.md", include_str!("../../../resources/prompts/discuss-change.md")),
        (
            "graduation/openspec-propose.md",
            include_str!("../../../resources/prompts/graduation/openspec-propose.md"),
        ),
        (
            "graduation/openspec-apply.md",
            include_str!("../../../resources/prompts/graduation/openspec-apply.md"),
        ),
        (
            "graduation/openspec-rework.md",
            include_str!("../../../resources/prompts/graduation/openspec-rework.md"),
        ),
    ];
    for (name, raw) in prompts {
        let lower = instruction_text(raw).to_lowercase();
        assert!(lower.contains("openspec change"), "{name} names the OpenSpec change");
        for bare in ["the change", "this change", "a change action", "new changes", "a change that"]
        {
            assert!(!lower.contains(bare), "{name} says {bare:?}");
        }
    }
    let text = instruction_text(include_str!("../../../resources/prompts/discuss-change.md"));
    let lower = text.to_lowercase();
    assert!(lower.contains("no change is created"), "the prompt names a change of the panel");
    assert!(text.contains("## Splitting the OpenSpec change"));
    assert!(text.contains("## Applying or reworking the OpenSpec change"));
}

// PDM-FR-TCDX: each prompt of a draft target and of an artifact target keeps a
// diagram edit, CALM included, out of a text edit and out of a call with text
// edits, and names no tool.
#[test]
fn the_discussion_prompts_keep_mermaid_and_calm_edits_apart_from_text_edits() {
    for (name, raw) in [
        ("discuss-draft.md", include_str!("../../../resources/prompts/discuss-draft.md")),
        ("discuss-artifact.md", include_str!("../../../resources/prompts/discuss-artifact.md")),
        ("comment.md", include_str!("../../../resources/prompts/comment.md")),
    ] {
        let text = instruction_text(raw);
        let start = text
            .find("### Edits to a Mermaid or CALM diagram")
            .unwrap_or_else(|| panic!("{name} lacks the diagram section"));
        let rest = &text[start + 3..];
        let section = &text[start..start + 3 + rest.find("\n#").unwrap_or(rest.len())];
        for needle in [
            "Mermaid diagram or a CALM diagram",
            "architecture file (`*.calm.json`)",
            "never goes in a text edit",
            "never in the same call as text edits",
            "the tool made for diagram edits",
            "a JSON object with a `nodes` array",
            "can not add a diagram to it or remove its diagram",
        ] {
            assert!(section.contains(needle), "{name} diagram section lacks {needle:?}");
        }
        for tool in ["propose_diagram_changes", "propose_draft_changes", "propose_prompt_changes"] {
            assert!(!section.contains(tool), "{name} diagram section names {tool}");
        }
    }
}
