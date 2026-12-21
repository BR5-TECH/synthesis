//! The milestone reminder (`EAC-execute-agent-cli.md` EAC-FR-WBIF,
//! EAC-FR-AXJP, EAC-FR-BIIM) and the served milestone tools of a launch
//! (EAC-FR-HRTK).
//!
//! The reminder is one launch file, the same for both vendors. Each vendor's
//! hook runs it with its own event name, and it reminds the agent only where
//! the author has seen no milestone update for 5 minutes.

use super::descriptor::{LaunchFile, LAUNCH_FILES_TARGET};

/// EAC contract surface: the fixed reminder text. It holds no single quote,
/// no double quote, and no backslash, so the script can print it inside one
/// quoted JSON string.
pub(super) const REMINDER: &str = "Milestone reminder from the Synthesis application, not from a \
tool: the author has seen no milestone update from you for 5 minutes. Call the update_milestones \
tool of the synthesis MCP server now, with the whole milestone list and a new now line.";

/// EAC-FR-AXJP: the name of the reminder script among the launch files.
pub(super) const REMINDER_SCRIPT_FILE: &str = "milestone-reminder.sh";

/// EAC-FR-WBIF: the heading of the milestone block (GRL-FR-KWPT). A correction
/// turn's instruction has no block (GRL-FR-LCSB).
const BLOCK_HEADING: &str = "## Milestones";

/// EAC-FR-WBIF: whether a task instruction holds the milestone block.
pub(super) fn instruction_holds_block(instruction: &str) -> bool {
    instruction.contains(BLOCK_HEADING)
}

/// EAC-FR-AXJP / EAC-FR-BIIM: the script. It prints nothing for a subagent and
/// for a call of the update tool, and otherwise reminds at most once every 5
/// minutes, and only where no update came in the last 5 minutes. The times are
/// kept under `/tmp/synthesis-milestones/`; a test names another directory
/// through `SYNTHESIS_MILESTONE_DIR`, which no launch sets.
pub(super) fn reminder_script() -> String {
    format!(
        r#"#!/bin/sh
# EAC-FR-AXJP / EAC-FR-BIIM: the milestone reminder of a Synthesis launch.
event="$1"
input=$(cat)
case "$input" in
  *'"agent_id"'*) exit 0 ;;
esac
dir="${{SYNTHESIS_MILESTONE_DIR:-/tmp/synthesis-milestones}}"
mkdir -p "$dir" 2>/dev/null || exit 0
case "$input" in
  *'"tool_name":"mcp__synthesis__update_milestones"'*|*'"tool_name": "mcp__synthesis__update_milestones"'*)
    touch "$dir/updated" 2>/dev/null
    exit 0 ;;
esac
recent() {{ [ -n "$(find "$dir/$1" -mmin -5 2>/dev/null)" ]; }}
if recent updated || recent reminded; then exit 0; fi
touch "$dir/reminded" 2>/dev/null || exit 0
printf '%s\n' '{{"hookSpecificOutput":{{"hookEventName":"'"$event"'","additionalContext":"{REMINDER}"}}}}'
exit 0
"#
    )
}

/// EAC-FR-BOXF: the reminder script as a launch file.
pub(super) fn reminder_launch_file() -> LaunchFile {
    LaunchFile { name: REMINDER_SCRIPT_FILE, contents: reminder_script().into_bytes() }
}

/// CCP-FR-WZJS / CDX-FR-WJZY: the hook command that runs the script for one
/// hook event.
pub(super) fn reminder_command(event: &str) -> String {
    format!("sh {LAUNCH_FILES_TARGET}/{REMINDER_SCRIPT_FILE} {event}")
}

#[cfg(test)]
mod tests {
    use super::*;

    // EAC-FR-VTLG, EAC contract surface: the reminder is fixed text that the
    // script can quote whole.
    #[test]
    fn the_reminder_text_needs_no_escape() {
        assert!(!REMINDER.contains(['\'', '"', '\\', '\n']));
        assert!(REMINDER.contains("update_milestones"));
        assert!(reminder_script().contains(REMINDER));
    }

    // EAC-FR-WBIF: the block heading decides whether a launch is reminded.
    #[test]
    fn the_block_heading_marks_an_instruction_with_the_block() {
        assert!(instruction_holds_block("Do it.\n\n## Milestones\n\nCall it."));
        assert!(!instruction_holds_block("Do it.\n\nAnswer the question again."));
    }

    // CCP-FR-WZJS, CDX-FR-WJZY: the command names the script and the event.
    #[test]
    fn the_command_runs_the_script_with_the_event() {
        assert_eq!(
            reminder_command("PreToolUse"),
            "sh /opt/synthesis/vendor/milestone-reminder.sh PreToolUse"
        );
    }
}
