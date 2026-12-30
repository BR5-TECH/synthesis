//! The instructions this loop uses (GRL-FR-GADT).
//!
//! Every one is a file under `resources/prompts/graduation/`, compiled into the
//! binary at build time. No run reads one from disk, an author cannot edit or
//! replace one, and no operation accepts, returns or overrides one. **No
//! instruction text is composed in this module**: everything that varies per run
//! travels in the structured task input.

use std::sync::LazyLock;

/// GRL-FR-DXLU: the instruction every work turn carries.
static WORK_SOURCE: &str = include_str!("../../../../resources/prompts/graduation/work.md");
/// GRL-FR-OTRH: the instruction every review turn carries.
static REVIEW_SOURCE: &str = include_str!("../../../../resources/prompts/graduation/review.md");
/// GRB: the instruction the semantic turn of a stream update carries.
static REBASE_SOURCE: &str = include_str!("../../../../resources/prompts/graduation/rebase.md");
/// GRL-FR-SLQF: the instruction every merge work turn carries.
static MERGE_WORK_SOURCE: &str =
    include_str!("../../../../resources/prompts/graduation/merge-work.md");
/// GRL-FR-MRVK: the instruction every merge review turn carries.
static MERGE_REVIEW_SOURCE: &str =
    include_str!("../../../../resources/prompts/graduation/merge-review.md");
/// GRL-FR-TZKR: the instruction the one turn of a PR summary run carries.
static PR_SUMMARY_SOURCE: &str =
    include_str!("../../../../resources/prompts/graduation/pr-summary.md");
/// GRL-FR-CUCL: the instructions of the three parts of a drift run.
static DRIFT_SCOPE_SOURCE: &str =
    include_str!("../../../../resources/prompts/graduation/drift-scope.md");
static DRIFT_COMPARE_SOURCE: &str =
    include_str!("../../../../resources/prompts/graduation/drift-compare.md");
static DRIFT_CONFIRM_SOURCE: &str =
    include_str!("../../../../resources/prompts/graduation/drift-confirm.md");
/// GXD-FR-KOEX / POD-FR-KCGG: the instruction the proof turn carries.
static PROOF_SOURCE: &str = include_str!("../../../../resources/prompts/graduation/proof.md");
/// AWK-FR-LHBF, GRL-FR-QMTV: the blocks a turn of a maintainer attempt carries
/// after its instruction.
static MAINTAINER_SOURCE: &str =
    include_str!("../../../../resources/prompts/graduation/maintainer.md");
/// What an undispatchable tool call is answered with.
static REFUSALS_SOURCE: &str = include_str!("../../../../resources/prompts/graduation/refusals.md");
/// GRL-FR-GADT, GRL-FR-FYKL, GRL-FR-APHV: the two blocks of a propose run.
static OPENSPEC_PROPOSE_SOURCE: &str =
    include_str!("../../../../resources/prompts/graduation/openspec-propose.md");
/// GRL-FR-GADT, GRL-FR-EUSF, GRL-FR-NWSC: the two blocks of an apply run.
static OPENSPEC_APPLY_SOURCE: &str =
    include_str!("../../../../resources/prompts/graduation/openspec-apply.md");
/// GRL-FR-GADT, GRL-FR-CWSA: the two blocks of a rework run.
static OPENSPEC_REWORK_SOURCE: &str =
    include_str!("../../../../resources/prompts/graduation/openspec-rework.md");

/// GRL-FR-YIJG: a prompt file's instruction text is its content with every
/// authoring comment removed. The files carry comments naming the requirements
/// they satisfy; an agent never sees them.
pub static WORK_PROMPT: LazyLock<String> =
    LazyLock::new(|| crate::prompts::instruction_text(WORK_SOURCE));
pub static REVIEW_PROMPT: LazyLock<String> =
    LazyLock::new(|| crate::prompts::instruction_text(REVIEW_SOURCE));
pub static REBASE_PROMPT: LazyLock<String> =
    LazyLock::new(|| crate::prompts::instruction_text(REBASE_SOURCE));
pub static MERGE_WORK_PROMPT: LazyLock<String> =
    LazyLock::new(|| crate::prompts::instruction_text(MERGE_WORK_SOURCE));
pub static MERGE_REVIEW_PROMPT: LazyLock<String> =
    LazyLock::new(|| crate::prompts::instruction_text(MERGE_REVIEW_SOURCE));
pub static PR_SUMMARY_PROMPT: LazyLock<String> =
    LazyLock::new(|| crate::prompts::instruction_text(PR_SUMMARY_SOURCE));
pub static OPENSPEC_PROPOSE: LazyLock<String> =
    LazyLock::new(|| crate::prompts::instruction_text(OPENSPEC_PROPOSE_SOURCE));
pub static OPENSPEC_APPLY: LazyLock<String> =
    LazyLock::new(|| crate::prompts::instruction_text(OPENSPEC_APPLY_SOURCE));
pub static OPENSPEC_REWORK: LazyLock<String> =
    LazyLock::new(|| crate::prompts::instruction_text(OPENSPEC_REWORK_SOURCE));
pub static PROOF_PROMPT: LazyLock<String> =
    LazyLock::new(|| crate::prompts::instruction_text(PROOF_SOURCE));
pub static DRIFT_SCOPE_PROMPT: LazyLock<String> =
    LazyLock::new(|| crate::prompts::instruction_text(DRIFT_SCOPE_SOURCE));
pub static DRIFT_COMPARE_PROMPT: LazyLock<String> =
    LazyLock::new(|| crate::prompts::instruction_text(DRIFT_COMPARE_SOURCE));
pub static DRIFT_CONFIRM_PROMPT: LazyLock<String> =
    LazyLock::new(|| crate::prompts::instruction_text(DRIFT_CONFIRM_SOURCE));
static MAINTAINER: LazyLock<String> =
    LazyLock::new(|| crate::prompts::instruction_text(MAINTAINER_SOURCE));
pub static REFUSALS: LazyLock<String> =
    LazyLock::new(|| crate::prompts::instruction_text(REFUSALS_SOURCE));

/// GRL-FR-TVXI: the section of `refusals.md` a review that could not be read is
/// asked again with. It names what could not be read and what to send instead.
pub const REFUSAL_REVIEW_RESULT: &str = "review_result";

/// The instruction one part carries.
pub fn instruction_for(part: &str) -> &'static str {
    match part {
        super::phases::PART_REVIEW => &REVIEW_PROMPT,
        super::phases::PART_SEMANTIC_MERGE => &REBASE_PROMPT,
        super::phases::PART_PROOF => &PROOF_PROMPT,
        // GRL-FR-GADT: a drift run compiles these three files alone.
        super::phases::PART_DRIFT_SCOPE => &DRIFT_SCOPE_PROMPT,
        super::phases::PART_DRIFT_COMPARE => &DRIFT_COMPARE_PROMPT,
        super::phases::PART_DRIFT_CONFIRM => &DRIFT_CONFIRM_PROMPT,
        _ => &WORK_PROMPT,
    }
}

/// GRL-GADT: the instruction one turn of one run carries.
///
/// A merge run never compiles `work.md`, `review.md` or `rebase.md`: its two
/// phases have instructions of their own.
pub fn instruction_for_run(run: &crate::graduation::GraduationRun, part: &str) -> &'static str {
    // GRL-FR-GADT: a PR summary run compiles `pr-summary.md` alone.
    if run.is_pr_summary() {
        return &PR_SUMMARY_PROMPT;
    }
    if run.is_merge() {
        // GRL-FR-GADT, GRL-FR-MRVK: the review part under either of its names.
        return match part {
            super::phases::PART_REVIEW | super::phases::PART_MERGE_REVIEW => &MERGE_REVIEW_PROMPT,
            _ => &MERGE_WORK_PROMPT,
        };
    }
    instruction_for(part)
}

/// GRL-FR-DXLU, GRL-FR-FYKL, GRL-FR-APHV, GRL-FR-EUSF, GRL-FR-NWSC,
/// GRL-FR-CWSA: the whole instruction of a turn. The work and review turns of
/// an OpenSpec run carry the block of their phase after the standing
/// instruction, with the change name filled in.
pub fn instruction_text_for_run(run: &crate::graduation::GraduationRun, part: &str) -> String {
    let base = with_openspec_block(run, part);
    let key = match part {
        super::phases::PART_WORK => "Maintainer work",
        super::phases::PART_REVIEW => "Maintainer review",
        _ => return base,
    };
    if run.attempt().is_none() {
        return base;
    }
    let block = phase_block(&MAINTAINER, key, ["Maintainer work", "Maintainer review"]);
    format!("{}\n\n{}\n", base.trim_end(), block)
}

/// The instruction of a part, with the block of an OpenSpec change run.
fn with_openspec_block(run: &crate::graduation::GraduationRun, part: &str) -> String {
    let base = instruction_for_run(run, part).to_string();
    let Some(data) = run.ruling_openspec() else {
        return base;
    };
    let (source, stem): (&str, &str) = match data.phase.as_str() {
        crate::graduation::change_runs::PHASE_APPLY => (&OPENSPEC_APPLY, "Apply"),
        crate::graduation::change_runs::PHASE_REWORK => (&OPENSPEC_REWORK, "Rework"),
        _ => (&OPENSPEC_PROPOSE, "Propose"),
    };
    let (work, review) = (format!("{stem} work"), format!("{stem} review"));
    let key = match part {
        super::phases::PART_WORK => &work,
        super::phases::PART_REVIEW => &review,
        _ => return base,
    };
    let block =
        phase_block(source, key, [&work, &review]).replace("{{ change-name }}", &data.change);
    format!("{}\n\n{}\n", base.trim_end(), block)
}

/// One block of an OpenSpec phase file: the text below its `## <key>` heading
/// line and up to the heading of the other block of the file.
fn phase_block(text: &str, key: &str, keys: [&str; 2]) -> String {
    let head = format!("## {key}\n");
    let Some(start) = text.find(&head).map(|at| at + head.len()) else {
        return String::new();
    };
    let rest = &text[start..];
    let end = keys
        .iter()
        .filter_map(|marker| rest.find(&format!("## {marker}\n")))
        .min()
        .unwrap_or(rest.len());
    rest[..end].trim().to_string()
}

const MILESTONES_HEADING: &str = "## Milestones";

/// GRL-FR-QQRS: the heading of the author block.
pub const AUTHOR_HEADING: &str = "## Asking the author while you work";

/// GRL-FR-LCSB: an instruction without its milestone block and its author
/// block, which is what a correction turn carries. A block is the section from
/// its heading to the next `## ` heading, or to the end of the text.
pub fn without_milestones(instruction: &str) -> String {
    without_section(&without_section(instruction, MILESTONES_HEADING), AUTHOR_HEADING)
}

/// The instruction without the section under `heading`, where it has one.
fn without_section(instruction: &str, heading: &str) -> String {
    let Some(start) = instruction.find(heading) else {
        return instruction.to_string();
    };
    let rest = &instruction[start + heading.len()..];
    let end = rest.find("\n## ").map(|at| start + heading.len() + at + 1);
    let mut kept = instruction[..start].to_string();
    if let Some(end) = end {
        kept.push_str(&instruction[end..]);
    } else {
        kept = kept.trim_end().to_string();
        kept.push('\n');
    }
    kept
}

/// The `## key` section of a document that holds several.
pub fn prompt_section(text: &str, key: &str) -> Option<String> {
    let head = format!("## {key}");
    let start = text.find(&head)? + head.len();
    let rest = &text[start..];
    let end = rest.find("\n## ").unwrap_or(rest.len());
    Some(rest[..end].trim().to_string())
}
