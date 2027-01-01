//! The events that a service sends to a laptop (RNC-FR-EVTS). A laptop accepts no
//! other name, so a host cannot act as a menu or as the window list.

/// The events of the backend that a window hears.
pub const ENVIRONMENT_EVENTS: &[&str] = &[
    "agent-activity-appended",
    "agent-dream-ended",
    "agent-live-text",
    "agent-surface-changed",
    "agent-turn-state-changed",
    "agent-memory-changed",
    "agents-changed",
    "ai-api-models-changed",
    "artifact-changed-externally",
    "branches-changed",
    "change-action-requests-changed",
    "change-edit-proposals-changed",
    "change-statistics-changed",
    "changes-updated",
    "compute-approval-changed",
    "compute-changed",
    "compute-notices-changed",
    "conversation-timeline-changed",
    "conversation-topics-changed",
    "delegation-changed",
    "delivery-source-changed",
    "delivery-plan-moved",
    "devcontainer-build-finished",
    "devcontainer-build-progress",
    "discussion-changed",
    "discussion-question-set-changed",
    "document-export-progress",
    "documents-changed",
    "task-change-proposals-changed",
    "task-history-changed",
    "task-prompt-changed",
    "task-publication-changed",
    "task-statistics-changed",
    "tasks-changed",
    "drift-changed",
    "edit-push-failed",
    "edit-redirect-changed",
    "embeddings-status-changed",
    "export-request-changed",
    "external-connections-changed",
    "factory-brief-changed",
    "factory-changed",
    "factory-inbox-changed",
    "factory-spend-changed",
    "git-operation-finished",
    "git-output-line",
    "github-delivery-plan-changed",
    "github-polling-changed",
    "github-tokens-changed",
    "graduation-log-records-appended",
    "graduation-queue-changed",
    "graduation-run-changed",
    "graduation-steering-changed",
    "hld-index-changed",
    "intake-changed",
    "log-records-appended",
    "maintainer-actions-changed",
    "map-plan-proposals-changed",
    "mcp-server-status-changed",
    "model-downgrade-detected",
    "new-change-proposals-changed",
    "new-task-proposals-changed",
    "operation-progress",
    "project-config:line-endings-changed",
    "project-image-build-finished",
    "project-image-build-progress",
    "project-tree-changed",
    "prompt-change-proposals-changed",
    "publication-metadata-changed",
    "publication-metadata-startup-failed",
    "reconcile-findings-changed",
    "remote-agents-changed",
    "remote-job-attention",
    "search-ended",
    "search-results",
    "synthesis-conflicts-changed",
    "synthesis-status-changed",
    "terminals-changed",
    "ticket-search-changed",
    "voice-activity-changed",
    "voice-ai-changed",
    "voice-chunk-changed",
    "voice-transcript-changed",
    "work-stream-update-progress",
    "work-streams-changed",
    "worktree-context-changed",
];

/// RNV-FR-NTFY: a notification for the laptop.
pub const NOTIFICATION: &str = "environment-notification";
/// RNC-FR-TRST: an address for the browser of the laptop.
pub const OPEN_URL: &str = "environment-open-url";

/// RNC-FR-GVSU: the event says that something changed and adds nothing to what the
/// window has, so one of two equal events is enough. A line of output is not such
/// an event, because two lines can be equal.
pub fn only_says_changed(name: &str) -> bool {
    ["-changed", "-updated", "-appended"].iter().any(|end| name.ends_with(end))
}

pub fn is_known(name: &str) -> bool {
    ENVIRONMENT_EVENTS.contains(&name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeSet, HashMap};

    /// The events that the laptop makes itself.
    const LAPTOP_EVENTS: &[&str] = &[
        "app-preferences:changed",
        "cloud-hosts-changed",
        "environment-changed",
        "menu:zoom-set",
        "notification-activated",
        "project-continued",
        "project-move-changed",
        "project-resynced",
        "project-taken",
        "project-window-close-requested",
        "project-windows-changed",
        "settings-window:changed",
        "settings-window:find",
        "settings-window:focus",
        "settings-window:present-failure",
        "settings-window:rehearsal-requested",
        "settings-window:route",
        "settings-window:save-and-close",
    ];

    fn sources(dir: &std::path::Path, into: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            let name = path.to_string_lossy().to_string();
            if path.is_dir() && !name.ends_with("/test") {
                sources(&path, into);
            } else if (name.ends_with(".ts") || name.ends_with(".tsx")) && !name.contains(".test.")
            {
                into.push(std::fs::read_to_string(&path).unwrap());
            }
        }
    }

    // RNC-FR-EVTS: each event that the frontend hears comes from the environment
    // or is one of the laptop. A new event that is in neither list would be
    // silent in a window of a remote project.
    #[test]
    fn every_event_of_the_frontend_has_a_side() {
        let mut files = Vec::new();
        sources(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../src"), &mut files);
        let constant = regex::Regex::new(r#"const ([A-Z][A-Z_0-9]+)\s*=\s*"([^"]+)""#).unwrap();
        let heard = regex::Regex::new(
            r#"\blisten(?:Project|Here)?(?:<[^;]*?>)?\(\s*(?:events\.)?([A-Z][A-Z_0-9]+|"[^"]+")"#,
        )
        .unwrap();
        let names: HashMap<String, String> = files
            .iter()
            .flat_map(|text| constant.captures_iter(text))
            .map(|found| (found[1].to_string(), found[2].to_string()))
            .collect();
        let heard: BTreeSet<String> = files
            .iter()
            .flat_map(|text| heard.captures_iter(text))
            .map(|found| {
                let name = found[1].trim_matches('"').to_string();
                names.get(&name).cloned().unwrap_or(name)
            })
            .collect();
        assert!(heard.len() > 70, "the scan finds the listeners: {}", heard.len());
        let lost: Vec<_> = heard
            .iter()
            .filter(|name| !is_known(name) && !LAPTOP_EVENTS.contains(&name.as_str()))
            .collect();
        assert!(lost.is_empty(), "no side has {lost:?}");
    }
}
