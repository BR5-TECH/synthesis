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
            r#""status": "skipped""#,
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

/// GRL-FR-QQRS, GRL-FR-SCQQ, GRL-FR-APTJ — each of the four instructions carries the author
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
        ] {
            assert!(block.contains(needed), "{name} author block lacks `{needed}`");
        }
        let milestones = text.find("## Milestones").expect("milestone block");
        let author = text.find(driver::prompts::AUTHOR_HEADING).expect("author block");
        assert!(milestones < author, "{name}: the author block stands after the milestone block");
    }
}

/// GRL-FR-DJPE, MLT-FR-WCYX — the example call of each block is a call the milestone tool
/// accepts: four milestones, one of each status, and a `now` line.
#[test]
fn the_example_of_each_block_is_an_accepted_call() {
    use crate::agent_mcp::ToolAnswer;
    use crate::tools::milestone_tool::{MilestoneStatus, MilestoneTools};
    for (name, source) in sources() {
        let text = instruction(source);
        let block = driver::prompts::prompt_section(&text, "Milestones").expect("the block");
        let example = block.split("```json").nth(1).and_then(|rest| rest.split("```").next());
        let arguments: serde_json::Value =
            serde_json::from_str(example.expect("an example")).expect("the example is JSON");
        let tools = MilestoneTools::new(None);
        let answer = tools.answer("update_milestones", arguments).expect("a tool");
        assert!(matches!(answer, ToolAnswer::Data(_)), "{name}: {answer:?}");
        let state = tools.state();
        assert_eq!(state.milestones.len(), 4, "{name}");
        for status in [
            MilestoneStatus::Pending,
            MilestoneStatus::InProgress,
            MilestoneStatus::Done,
            MilestoneStatus::Skipped,
        ] {
            assert_eq!(state.milestones.iter().filter(|m| m.status == status).count(), 1, "{name}");
        }
        assert!(state.now.is_some(), "{name}");
    }
}

/// GRL-FR-LCSB — the other instructions and `refusals.md` carry no block.
#[test]
fn the_other_instructions_carry_no_milestone_block() {
    for source in [
        include_str!("../../../../resources/prompts/graduation/rebase.md"),
        include_str!("../../../../resources/prompts/graduation/pr-summary.md"),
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
