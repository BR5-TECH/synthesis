//! The milestone block of the four graduation instructions
//! (`GRL-graduation-loop.md` GRL-FR-KWPT, GRL-FR-LCBJ, GRL-FR-PCRD, GRL-FR-BZMH, GRL-FR-DJPE, GRL-FR-NDRY,
//! GRL-FR-LCSB).

use super::*;

fn sources() -> [(&'static str, &'static str); 4] {
    [
        ("work.md", include_str!("../../../../resources/prompts/graduation/work.md")),
        ("review.md", include_str!("../../../../resources/prompts/graduation/review.md")),
        ("merge-work.md", include_str!("../../../../resources/prompts/graduation/merge-work.md")),
        (
            "merge-review.md",
            include_str!("../../../../resources/prompts/graduation/merge-review.md"),
        ),
    ]
}

fn instruction(source: &str) -> String {
    crate::prompts::instruction_text(source)
}

/// GRL-FR-KWPT, GRL-FR-LCBJ, GRL-FR-PCRD, GRL-FR-BZMH, GRL-FR-DJPE, GRL-FR-NDRY, GRL-FR-MRYO,
/// GRL-FR-KRTI — each of the four instructions carries the block: the two tools, the whole list in
/// each call, the moments of a call, plan changes, the continued turn, the subagents and the
/// reminder, a refused call, a missing tool, the limits, the example, and no deliverable.
#[test]
fn each_of_the_four_instructions_carries_the_milestone_block() {
    for (name, source) in sources() {
        let text = instruction(source);
        let block = driver::prompts::prompt_section(&text, "Milestones")
            .unwrap_or_else(|| panic!("{name} has no milestone block"));
        for needed in [
            "`update_milestones`",
            "`read_milestones`",
            "`synthesis` MCP server",
            "first short look at the task",
            "name the parts of this task, not generic steps",
            "as many as the task needs",
            "the whole list",
            "`pending`, `in_progress`, `done`, or `skipped`",
            "each time a milestone starts or ends, and each time the plan changes",
            "`now`",
            "every few minutes",
            "add, remove, rename, split, or skip",
            "true at every moment",
            "Do not write it at the end",
            "call `read_milestones` first and continue that list",
            "Your subagents do not call them",
            "comes from the Synthesis application",
            "correct the arguments, and call again",
            "not in your tool set",
            "depends on it to see your progress",
            "for display only",
            "changes no state, no stage, and no verdict",
            "120 characters",
            "300",
            r#""status": "in_progress""#,
            "`items`",
            "Do not give one item that repeats the milestone",
            "say why in `plan_change`",
            "at most 12 items, one call at most 60",
        ] {
            assert!(block.contains(needed), "{name} block lacks `{needed}`");
        }
        assert!(!block.contains("SYNTHESIS_MILESTONE"), "{name} block holds a text marker");
        for deliverable in ["specification", "write a test", "implementation"] {
            assert!(!block.contains(deliverable), "{name} block names a deliverable");
        }
        assert!(!block.contains("never a failure"), "{name} block makes markers optional");
        assert!(
            !text.contains("<!--"),
            "{name}: authoring comments are removed before the agent reads the file"
        );
    }
}

/// GRL-FR-QQRS, GRL-FR-SCQQ, GRL-FR-APTJ, GRL-FR-HNBX, GRL-FR-BTOY — each of the four instructions carries the author
/// block after the milestone block: the tool form in place of `escalation_required`, one call with
/// every question, the two answers, `read_decisions`, and the fallback where the tools are absent.
#[test]
fn each_of_the_four_instructions_carries_the_author_block() {
    for (name, source) in sources() {
        let text = instruction(source);
        let block = driver::prompts::prompt_section(&text, "Asking the author while you work")
            .unwrap_or_else(|| panic!("{name} has no author block"));
        for needed in [
            "`escalate_to_user`",
            "not through the outcome `escalation_required`",
            "Ask once, with every question you are stuck on",
            "`answered: true`, continue your work",
            "`answered: false`, stop your work and end your turn at once",
            "`next` text",
            "the task, the repository, and the author's decisions",
            "`read_decisions`",
            "after your turn started",
            "not in your tool set, escalate as the response contract says",
            // GRL-FR-HNBX: the two tools that do not wait.
            "`notify_author`",
            "`propose_follow_up`",
            "Do not do that work in your turn",
            "Neither call waits",
            "Progress goes into the milestones",
            // GRL-FR-BTOY: the messages of the author.
            "Each answer of a `synthesis` tool carries `author_messages_waiting`. Where it \
             is more than 0, call `read_author_messages`",
            // GRL-FR-NBEC: the pull request tools.
            "Where the pull request tools are in your tool set",
            "The application opens the pull request by itself when the run is complete",
            "Create one only where the task or the author asks for it",
        ] {
            assert!(block.contains(needed), "{name} author block lacks `{needed}`");
        }
        // RST-FR-GQSE: only a turn that does the work gets a text of the
        // Maintainer, and its instruction says what such a text is.
        let advice = block.contains("no decision of the author");
        assert_eq!(advice, !name.contains("review"), "{name}");
        let milestones = text.find("## Milestones").expect("milestone block");
        let author = text.find(driver::prompts::AUTHOR_HEADING).expect("author block");
        assert!(milestones < author, "{name}: the author block stands after the milestone block");
    }
}

/// GRL-FR-PNNV, GRL-FR-UNRG, GRL-FR-VVOS — the work blocks ask for every open finding in an item,
/// the merge work block for every conflict too, and the review blocks for a first milestone that
/// re-checks the open findings.
#[test]
fn each_block_says_what_its_items_address() {
    let block = |at: usize| {
        let text = instruction(sources()[at].1);
        driver::prompts::prompt_section(&text, "Milestones").expect("the block")
    };
    let (work, review, merge_work, merge_review) = (block(0), block(1), block(2), block(3));
    assert!(work.contains("Every finding in `input.open_findings` is in the `addresses`"));
    assert!(!work.contains("input.merge"), "a work turn has no conflict");
    assert!(merge_work.contains("Every conflict in `input.merge.conflicts` and every finding"));
    for text in [review, merge_review] {
        assert!(text.contains("your first milestone is `Re-check the open findings`"));
        assert!(text.contains("one item for each open finding, in the order of the input"));
    }
}

/// GRL-FR-DJPE, MLT-FR-WCYX, MLT-FR-MHVS — the example call of each block is a call the milestone
/// tool accepts where the IDs it names are open: three milestones, one of them with three items, a
/// `now` line, and a `plan_change`.
#[test]
fn the_example_of_each_block_is_an_accepted_call() {
    use crate::agent_mcp::ToolAnswer;
    use crate::tools::milestone_tool::MilestoneTools;
    for (name, source) in sources() {
        let text = instruction(source);
        let block = driver::prompts::prompt_section(&text, "Milestones").expect("the block");
        let example = block.split("```json").nth(1).and_then(|rest| rest.split("```").next());
        let arguments: serde_json::Value =
            serde_json::from_str(example.expect("an example")).expect("the example is JSON");
        assert!(arguments["plan_change"].is_string(), "{name}");
        let ids = ["R1.1", "R1.2", "R1.3", "C1", "C2"].map(String::from).to_vec();
        let tools = MilestoneTools::new(None, ids);
        let answer = tools.answer("update_milestones", arguments).expect("a tool");
        assert!(matches!(answer, ToolAnswer::Data(_)), "{name}: {answer:?}");
        let state = tools.state();
        assert_eq!(state.milestones.len(), 3, "{name}");
        let with_items: Vec<_> = state.milestones.iter().filter(|m| !m.items.is_empty()).collect();
        assert_eq!(with_items.len(), 1, "{name}");
        assert_eq!(with_items[0].items.len(), 3, "{name}");
        assert!(with_items[0].items.iter().any(|i| !i.addresses.is_empty()), "{name}");
        assert!(state.now.is_some(), "{name}");
    }
}

/// GRL-FR-LCSB — the other instructions and `refusals.md` carry no block.
#[test]
fn the_other_instructions_carry_no_milestone_block() {
    for source in [
        include_str!("../../../../resources/prompts/graduation/rebase.md"),
        include_str!("../../../../resources/prompts/graduation/pr-summary.md"),
        include_str!("../../../../resources/prompts/graduation/drift-scope.md"),
        include_str!("../../../../resources/prompts/graduation/drift-compare.md"),
        include_str!("../../../../resources/prompts/graduation/drift-confirm.md"),
        include_str!("../../../../resources/prompts/graduation/refusals.md"),
    ] {
        assert!(!instruction(source).contains("## Milestones"));
        assert!(!instruction(source).contains("update_milestones"));
        // GRL-FR-LCSB: nor the author block.
        assert!(!instruction(source).contains(driver::prompts::AUTHOR_HEADING));
        assert!(!instruction(source).contains("read_decisions"));
    }
}

/// GRL-FR-LCSB — without the block, an instruction keeps every other section.
#[test]
fn an_instruction_without_its_block_keeps_every_other_section() {
    for (name, source) in sources() {
        let text = instruction(source);
        let stripped = driver::prompts::without_milestones(&text);
        assert!(!stripped.contains("update_milestones"), "{name}");
        assert!(!stripped.contains("## Milestones"), "{name}");
        let headings = |t: &str| -> Vec<String> {
            t.lines().filter(|l| l.starts_with("## ")).map(str::to_string).collect()
        };
        let mut expected = headings(&text);
        expected.retain(|h| h != "## Milestones" && h != driver::prompts::AUTHOR_HEADING);
        assert_eq!(headings(&stripped), expected, "{name}");
        assert!(!stripped.contains("read_decisions"), "{name}: the author block goes too");
    }
    assert_eq!(driver::prompts::without_milestones("no block\n"), "no block\n");
    assert_eq!(driver::prompts::without_milestones("a\n\n## Milestones\n\nx\n"), "a\n");
}

/// GRL-FR-LCSB, GRL-FR-KWPT — a review turn carries the block, and the correction turn that asks
/// it again does not.
#[test]
fn a_correction_turn_carries_no_milestone_block() {
    let fx = Fixture::new();
    let stream = fx.stream("editor");
    let run = fx.enqueue(&stream, "Add the empty state to the panel.");
    let dispatch = ScriptedDispatch::new(vec![
        Turn::work().writing("src/panel.ts", "1\n"),
        Turn::answering(Answer::RawResult(serde_json::json!({
            "verdict": "maybe",
            "rationale": "I am not sure."
        }))),
        Turn::ready(),
    ]);
    let run = fx.drive(&run, dispatch.clone());
    assert_eq!(run.state, GraduationRunState::Completed);

    let work = dispatch.of_part("work");
    assert!(work[0].instruction.contains("## Milestones"));
    let review = dispatch.of_part("review");
    assert_eq!(review.len(), 2);
    assert!(review[0].instruction.contains("## Milestones"));
    assert!(!review[1].instruction.contains("## Milestones"));
    assert!(review[0].instruction.contains(driver::prompts::AUTHOR_HEADING));
    assert!(!review[1].instruction.contains(driver::prompts::AUTHOR_HEADING), "GRL-FR-LCSB");
    assert!(review[1].instruction.contains("## What you have been given"));
}
