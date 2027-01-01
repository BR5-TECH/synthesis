//! The canonical list of Tauri command names exposed to the frontend.
//!
//! Split out of `lib.rs`, which the project's own rule keeps under a thousand
//! lines: the list grows with every command and is the one part of that file
//! that grows without the module gaining any behaviour. Nothing else moved with
//! it — the builder, the handler registration, and the setup chain all stay
//! where they were.

/// RNC-FR-CLAS: where a command runs that a window of a remote environment calls.
/// A command of any other window runs on this computer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    /// Where the project of the window is.
    Environment,
    /// Always on the laptop.
    Laptop,
    /// It has a rule of its own (`environment/laptop/routes.rs`).
    Both,
}

use Class::{Both as BOTH, Environment as ENVIRONMENT, Laptop as LAPTOP};

/// The class of a command.
pub fn class_of(name: &str) -> Option<Class> {
    COMMANDS.iter().find(|(command, _)| *command == name).map(|(_, class)| *class)
}

/// RNC-FR-OZKD: the commands of CEX-FR-IXRE that a project has. A window sends them
/// without a wait for each answer, so a connection keeps their order. Each one
/// does work of constant time (CEX-FR-VWRP).
pub fn keeps_order(name: &str) -> bool {
    matches!(name, "write_terminal_input" | "resize_terminal" | "acknowledge_terminal_output")
}

/// RNC-FR-PSWO: the commands that carry a document or an image, and no secret.
/// Their arguments go out packed.
pub fn carries_document(name: &str) -> bool {
    matches!(
        name,
        "save_artifact_contents"
            | "save_task_file_contents"
            | "save_terminal_paste_image"
            | "store_task_image"
    )
}

/// Canonical list of Tauri command names exposed to the frontend.
///
/// Keep this list in lock-step with the entries passed to
/// `tauri::generate_handler!` in `run()`. Per CLAUDE.md, an unregistered command
/// silently fails at runtime — the unit test below asserts each expected name is
/// present so removing a command from `generate_handler!` without updating this
/// list is caught locally (`lib_tests.rs`). (Each domain module additionally pins its own command
/// fns in scope via `*_are_in_scope` tests, so a rename fails to compile there.)
pub const COMMANDS: &[(&str, Class)] = &[
    // RNC-remote-connection.md.
    ("list_environments", LAPTOP),
    ("connect_environment", LAPTOP),
    ("disconnect_environment", LAPTOP),
    ("retry_environment", LAPTOP),
    ("save_environment", LAPTOP),
    ("remove_environment", LAPTOP),
    ("pair_environment", LAPTOP),
    ("list_ssh_config_hosts", LAPTOP),
    ("list_projects_to_clone", LAPTOP),
    ("install_environment_tools", LAPTOP),
    ("list_laptop_ssh_hosts", LAPTOP),
    ("list_tailscale_computers", LAPTOP),
    ("update_environment_service", LAPTOP),
    ("copy_settings_to_environment", LAPTOP),
    ("list_changed_settings", LAPTOP),
    ("list_environment_windows", LAPTOP),
    // PMV-project-move.md.
    ("check_project_move", LAPTOP),
    ("start_project_move", LAPTOP),
    ("get_project_move", LAPTOP),
    ("cancel_project_move", LAPTOP),
    ("find_laptop_copy", LAPTOP),
    // CLH-cloud-hosts.md.
    ("suggest_host_need", LAPTOP),
    ("find_host_offers", LAPTOP),
    ("create_cloud_host", LAPTOP),
    ("continue_cloud_host_creation", LAPTOP),
    ("cancel_cloud_host_creation", LAPTOP),
    ("list_cloud_hosts", LAPTOP),
    ("start_cloud_host", LAPTOP),
    ("stop_cloud_host", LAPTOP),
    ("resize_cloud_host", LAPTOP),
    ("set_cloud_host_idle_stop", LAPTOP),
    ("check_cloud_host_work", LAPTOP),
    ("delete_cloud_host", LAPTOP),
    ("forget_cloud_host", LAPTOP),
    // VOP-voice-ai-providers.md.
    ("list_voice_ai_integrations", ENVIRONMENT),
    ("verify_voice_ai_integration", ENVIRONMENT),
    ("set_voice_ai_routes", ENVIRONMENT),
    ("set_voice_ai_default_voice", ENVIRONMENT),
    ("set_voice_ai_speech_options", ENVIRONMENT),
    ("set_active_voice_ai_integration", ENVIRONMENT),
    ("clear_voice_ai_integration", ENVIRONMENT),
    ("list_voice_ai_models", ENVIRONMENT),
    ("list_voice_ai_voices", ENVIRONMENT),
    ("start_voice_capture", ENVIRONMENT),
    ("append_voice_capture", ENVIRONMENT),
    ("finish_voice_capture", ENVIRONMENT),
    ("retry_voice_capture", ENVIRONMENT),
    ("cancel_voice_capture", ENVIRONMENT),
    ("speak_voice_segment", ENVIRONMENT),
    ("cancel_voice_speech", ENVIRONMENT),
    ("open_voice_activity_session", ENVIRONMENT),
    ("feed_voice_activity", ENVIRONMENT),
    ("set_voice_activity_gate", ENVIRONMENT),
    ("close_voice_activity_session", ENVIRONMENT),
    ("list_recent_projects", LAPTOP),
    ("open_project_at_path", BOTH),
    ("open_project_from_git_url", BOTH),
    ("create_project", BOTH),
    ("load_layout_preferences", ENVIRONMENT),
    ("save_layout_preferences", ENVIRONMENT),
    ("load_workspace_state", ENVIRONMENT),
    ("save_workspace_state", ENVIRONMENT),
    ("browse_for_folder", LAPTOP),
    // AII-FR-05: point at a CLI binary detection could not find.
    ("browse_for_file", LAPTOP),
    // LOG-FR-17 / FSA-FR-16: where an export is written.
    ("browse_for_save_path", LAPTOP),
    // What an agent CLI did, per run (AGV-agent-activity.md).
    ("read_agent_activity", ENVIRONMENT),
    // Session logging (LGC-logging.md / LOG-logs.md).
    ("append_log_records", BOTH),
    ("query_logs", ENVIRONMENT),
    ("export_logs", BOTH),
    // Picker window re-centering on re-show (PPK-FR-12).
    ("center_picker", LAPTOP),
    // The Settings child window (SWN-settings-windows.md SWN-FR-13,
    // SWN-FR-08).
    ("open_settings_window", LAPTOP),
    ("finish_settings_close", LAPTOP),
    ("get_settings_window_context", LAPTOP),
    // User-global settings (GSS-global-settings-storage.md).
    ("load_app_preferences", LAPTOP),
    ("save_app_preferences", LAPTOP),
    // Installed font families for the Appearance typography controls
    // (FNT-font-enumeration.md FNT-FR-01).
    ("list_system_fonts", LAPTOP),
    // Try it out of the OpenAPI view (OHR-openapi-http-request.md
    // OHR-FR-WNXA).
    ("send_http_request", ENVIRONMENT),
    ("remove_recent_project", LAPTOP),
    ("clear_recent_projects", LAPTOP),
    ("pin_recent_project", LAPTOP),
    ("unpin_recent_project", LAPTOP),
    ("list_installed_plugins", ENVIRONMENT),
    ("install_plugin", ENVIRONMENT),
    ("uninstall_plugin", ENVIRONMENT),
    ("list_agent_adapters", ENVIRONMENT),
    ("install_adapter", ENVIRONMENT),
    // Library tree (PST-project-storage.md / ASC-artifact-scanning.md).
    ("list_tree_children", ENVIRONMENT),
    ("list_tree_path", ENVIRONMENT),
    ("filter_project_tree", ENVIRONMENT),
    ("list_project_artifacts", ENVIRONMENT),
    ("search_project_paths", ENVIRONMENT),
    ("existing_project_paths", ENVIRONMENT),
    ("rescan_project_tree", ENVIRONMENT),
    ("assign_artifact_type", ENVIRONMENT),
    ("clear_artifact_type", ENVIRONMENT),
    // Library file operations (PST-project-storage.md / LIB-library.md).
    ("delete_path", ENVIRONMENT),
    ("rename_path", ENVIRONMENT),
    ("open_in_system_terminal", BOTH),
    ("reveal_in_file_manager", BOTH),
    ("copy_path_into_folder", ENVIRONMENT),
    // Plain-file creation (PST-project-storage.md / NFI-new-file.md).
    ("create_file", ENVIRONMENT),
    // Folder creation (PST-project-storage.md / NFW-new-folder.md).
    ("create_folder", ENVIRONMENT),
    // Typed-artifact creation (PST-project-storage.md /
    // NTA-new-typed-artifact.md).
    ("create_typed_file", ENVIRONMENT),
    // Tasks — the New Artifact workspace and the Tasks panel
    // (NAW-new-artifact.md / DRP-tasks-panel.md).
    ("list_tasks", ENVIRONMENT),
    ("create_task", ENVIRONMENT),
    ("search_tasks", ENVIRONMENT),
    ("open_task", ENVIRONMENT),
    ("rename_task", ENVIRONMENT),
    ("set_task_status", ENVIRONMENT),
    ("delete_task", ENVIRONMENT),
    // Tasks folders (DRS-task-storage.md / DRP-tasks-panel.md).
    ("create_tasks_folder", ENVIRONMENT),
    ("rename_tasks_folder", ENVIRONMENT),
    ("delete_tasks_folder", ENVIRONMENT),
    ("move_task_to_folder", ENVIRONMENT),
    ("move_tasks_folder", ENVIRONMENT),
    ("read_task_statistics", ENVIRONMENT),
    ("record_task_editing_interval", ENVIRONMENT),
    ("load_task_file_contents", ENVIRONMENT),
    ("save_task_file_contents", ENVIRONMENT),
    // Task assets (DAS-task-assets.md). `read_prompt_images` and
    // `sweep_project_task_assets` are deliberately absent: the first is the one
    // path by which asset bytes reach a conversation and is registered as no
    // command so no frontend call reaches it (DAS-FR-22), and the second is the
    // application's own lifecycle trigger (DAS-FR-19).
    ("store_task_image", ENVIRONMENT),
    ("read_task_image", ENVIRONMENT),
    ("discard_task_image", ENVIRONMENT),
    ("sweep_task_assets", ENVIRONMENT),
    // GitHub publication (GHP-github-publication.md).
    ("get_task_publication", ENVIRONMENT),
    ("list_publication_remotes", ENVIRONMENT),
    ("publish_task_to_github", ENVIRONMENT),
    ("load_publication_metadata", ENVIRONMENT),
    ("get_publication_metadata_cache", ENVIRONMENT),
    ("refresh_publication_metadata", ENVIRONMENT),
    ("take_publication_metadata_startup_failure", ENVIRONMENT),
    ("get_github_publication_settings", ENVIRONMENT),
    ("set_github_publication_settings", ENVIRONMENT),
    ("list_github_issue_types", ENVIRONMENT),
    ("retry_task_publication", ENVIRONMENT),
    ("resolve_task_publication_conflict", ENVIRONMENT),
    ("cancel_task_publication_conflict", ENVIRONMENT),
    ("cancel_task_publication_attempt", ENVIRONMENT),
    ("update_task_on_github", ENVIRONMENT),
    ("open_publication_issue", ENVIRONMENT),
    ("get_note_publication_availability", ENVIRONMENT),
    ("publish_note_to_github", ENVIRONMENT),
    ("open_publication_repository_issue", ENVIRONMENT),
    // GitHub polling (GPP-github-polling.md).
    ("list_github_projects", ENVIRONMENT),
    ("list_github_project_statuses", ENVIRONMENT),
    ("get_github_polling_state", ENVIRONMENT),
    ("set_github_polling_settings", ENVIRONMENT),
    ("poll_github_ready_issues", ENVIRONMENT),
    ("claim_ready_issue", ENVIRONMENT),
    ("retry_github_claim", ENVIRONMENT),
    ("acknowledge_github_claim", ENVIRONMENT),
    ("open_ready_issue", ENVIRONMENT),
    // Graduation (GRD-graduation.md / GRU-graduation-runs.md /
    // GRV-graduation-review.md). `agent_for`,
    // `recompute_manifest`, `execution_directory`, `record_escalation`,
    // `record_checkpoint`, and `publish_change_set` are deliberately absent:
    // each is an internal seam that launches an agent, computes the manifest,
    // or writes into a worktree the author is not looking at (GXD-FR-DRFF,
    // GRB-FR-CYWM).
    // Work streams (WKS-work-streams.md / WSS-work-stream-selector.md).
    ("create_work_stream", ENVIRONMENT),
    ("list_work_streams", ENVIRONMENT),
    // TRS-terminal-sessions.md
    ("list_terminal_targets", ENVIRONMENT),
    ("list_terminals", ENVIRONMENT),
    ("terminal_persistence_status", ENVIRONMENT),
    ("run_diagnostics", ENVIRONMENT),
    ("open_login_items", LAPTOP),
    ("create_terminal", ENVIRONMENT),
    ("attach_terminal", ENVIRONMENT),
    ("detach_terminal", ENVIRONMENT),
    ("write_terminal_input", ENVIRONMENT),
    ("save_terminal_paste_image", ENVIRONMENT),
    ("resize_terminal", ENVIRONMENT),
    ("acknowledge_terminal_output", ENVIRONMENT),
    ("set_terminal_pinned", ENVIRONMENT),
    ("set_terminal_label", ENVIRONMENT),
    ("set_terminal_theme", ENVIRONMENT),
    ("close_terminal", ENVIRONMENT),
    // ERS-edit-redirect-session.md.
    ("get_edit_redirect", ENVIRONMENT),
    ("set_edit_redirect", ENVIRONMENT),
    ("clear_edit_redirect", ENVIRONMENT),
    ("get_edit_destinations", ENVIRONMENT),
    ("set_prompt_change_destination", ENVIRONMENT),
    ("list_removed_work_streams", ENVIRONMENT),
    ("dismiss_removed_work_stream", ENVIRONMENT),
    ("get_work_stream", ENVIRONMENT),
    ("update_work_stream", ENVIRONMENT),
    ("get_work_stream_update", ENVIRONMENT),
    ("answer_work_stream_update_escalation", ENVIRONMENT),
    ("retry_work_stream_update", ENVIRONMENT),
    ("clear_work_stream_update", ENVIRONMENT),
    ("cancel_work_stream_update", ENVIRONMENT),
    ("delete_work_stream", ENVIRONMENT),
    ("get_synthesis_status", ENVIRONMENT),
    ("retry_synthesis_sync", ENVIRONMENT),
    ("start_synthesis_migration", ENVIRONMENT),
    ("remove_old_synthesis_copies", ENVIRONMENT),
    ("share_tasks", ENVIRONMENT),
    // CFR-synthesis-conflicts.md.
    ("list_synthesis_conflicts", ENVIRONMENT),
    ("decide_synthesis_conflicts", ENVIRONMENT),
    ("undo_synthesis_conflict", ENVIRONMENT),
    ("close_synthesis_conflicts", ENVIRONMENT),
    ("read_synthesis_conflict_image", ENVIRONMENT),
    ("get_work_stream_uncommitted_paths", ENVIRONMENT),
    ("start_graduation", ENVIRONMENT),
    ("start_direct_graduation", ENVIRONMENT),
    // OCR-openspec-change-runs.md OCR-FR-IDFC.
    ("start_change_apply", ENVIRONMENT),
    ("start_change_rework", ENVIRONMENT),
    // CAR-change-action-requests.md.
    ("list_change_action_requests", ENVIRONMENT),
    ("confirm_change_action_request", ENVIRONMENT),
    ("decline_change_action_request", ENVIRONMENT),
    ("start_pull_request_summary", ENVIRONMENT),
    ("list_branch_completed_runs", ENVIRONMENT),
    ("preflight_direct_graduation", ENVIRONMENT),
    ("list_graduation_queue", ENVIRONMENT),
    ("get_graduation_run", ENVIRONMENT),
    ("get_run_pull_request", ENVIRONMENT),
    ("refresh_run_pull_request", ENVIRONMENT),
    ("refresh_stream_pull_requests", ENVIRONMENT),
    ("create_run_pull_request", ENVIRONMENT),
    ("stop_run_assistance", ENVIRONMENT),
    ("resume_run_assistance", ENVIRONMENT),
    ("get_assisted_work_availability", ENVIRONMENT),
    ("watch_run_pull_requests", ENVIRONMENT),
    ("get_graduation_capacity", ENVIRONMENT),
    ("read_graduation_logs", ENVIRONMENT),
    ("read_graduation_log_rows", ENVIRONMENT),
    ("read_graduation_log_outline", ENVIRONMENT),
    ("read_graduation_call_detail", ENVIRONMENT),
    ("get_task_graduation", ENVIRONMENT),
    ("answer_graduation_escalation", ENVIRONMENT),
    ("answer_graduation_permission", ENVIRONMENT),
    ("acknowledge_agent_note", ENVIRONMENT),
    ("create_note_task", ENVIRONMENT),
    ("decide_follow_up", ENVIRONMENT),
    ("steer_graduation_turn", ENVIRONMENT),
    ("withdraw_graduation_steering", ENVIRONMENT),
    ("continue_graduation_run", ENVIRONMENT),
    ("pause_graduation_run", ENVIRONMENT),
    ("set_graduation_auto_start", ENVIRONMENT),
    ("reorder_graduation_run", ENVIRONMENT),
    ("discard_graduation_run", ENVIRONMENT),
    ("send_back_graduation_run", ENVIRONMENT),
    ("restart_graduation_run", ENVIRONMENT),
    ("revert_graduation_run", ENVIRONMENT),
    ("restart_proof_step", ENVIRONMENT),
    ("read_proof", ENVIRONMENT),
    ("read_task_proof", ENVIRONMENT),
    ("get_task_proof_status", ENVIRONMENT),
    ("get_change_proof_status", ENVIRONMENT),
    ("publish_proof", ENVIRONMENT),
    ("archive_graduation_run", ENVIRONMENT),
    ("unarchive_graduation_run", ENVIRONMENT),
    ("list_task_history", ENVIRONMENT),
    ("load_task_history_entry", ENVIRONMENT),
    ("list_task_change_proposals", ENVIRONMENT),
    ("load_task_change_proposal_hunks", ENVIRONMENT),
    ("accept_task_change_hunk", ENVIRONMENT),
    ("accept_task_change_hunks", ENVIRONMENT),
    ("reject_task_change_hunk", ENVIRONMENT),
    ("set_task_change_hunk_discussing", ENVIRONMENT),
    ("edit_task_change_hunk", ENVIRONMENT),
    ("decline_task_change_proposal", ENVIRONMENT),
    ("list_new_task_proposals", ENVIRONMENT),
    ("load_new_task_proposal_body", ENVIRONMENT),
    ("accept_new_task_proposal", ENVIRONMENT),
    ("reject_new_task_proposal", ENVIRONMENT),
    ("confirm_task_decomposition", ENVIRONMENT),
    ("read_change_image", ENVIRONMENT),
    ("list_change_versions", ENVIRONMENT),
    ("read_change_version", ENVIRONMENT),
    ("read_change_statistics", ENVIRONMENT),
    ("record_change_working_interval", ENVIRONMENT),
    ("list_new_change_proposals", ENVIRONMENT),
    ("load_new_change_proposal_files", ENVIRONMENT),
    ("accept_new_change_proposal", ENVIRONMENT),
    ("reject_new_change_proposal", ENVIRONMENT),
    ("complete_new_change_decision", ENVIRONMENT),
    ("confirm_change_split", ENVIRONMENT),
    ("list_change_edit_proposals", ENVIRONMENT),
    ("load_change_edit_proposal_hunks", ENVIRONMENT),
    ("accept_change_edit_hunk", ENVIRONMENT),
    ("reject_change_edit_hunk", ENVIRONMENT),
    ("set_change_edit_hunk_discussing", ENVIRONMENT),
    ("edit_change_edit_hunk", ENVIRONMENT),
    ("decline_change_edit_proposal", ENVIRONMENT),
    ("complete_change_edit_decision", ENVIRONMENT),
    ("list_prompt_change_proposals", ENVIRONMENT),
    ("load_prompt_change_proposal_hunks", ENVIRONMENT),
    ("accept_prompt_change_hunk", ENVIRONMENT),
    ("accept_prompt_change_hunks", ENVIRONMENT),
    ("undo_prompt_change_acceptance", ENVIRONMENT),
    ("reject_prompt_change_hunk", ENVIRONMENT),
    ("set_prompt_change_hunk_discussing", ENVIRONMENT),
    ("edit_prompt_change_hunk", ENVIRONMENT),
    ("decline_prompt_change_proposal", ENVIRONMENT),
    ("complete_prompt_change_decision", ENVIRONMENT),
    // Artifact contents (PST-project-storage.md / EDT-editor.md).
    ("load_artifact_contents_by_id", ENVIRONMENT),
    ("save_artifact_contents", ENVIRONMENT),
    ("validate_flow_document", ENVIRONMENT),
    ("load_flow_delivery_state", ENVIRONMENT),
    ("find_flow_items_for_task", ENVIRONMENT),
    ("analyze_flow_overlap", ENVIRONMENT),
    // Delivery machine state (DMS-delivery-machine-state.md).
    ("load_delivery_layout", ENVIRONMENT),
    ("save_delivery_layout", ENVIRONMENT),
    ("load_delivery_view", ENVIRONMENT),
    ("save_delivery_view", ENVIRONMENT),
    // Delivery source (DSR-delivery-source.md).
    ("get_delivery_settings", ENVIRONMENT),
    ("set_delivery_settings", ENVIRONMENT),
    ("get_delivery_source", ENVIRONMENT),
    ("take_delivery_plan_notice", ENVIRONMENT),
    ("publish_delivery_to_github", ENVIRONMENT),
    ("export_delivery_to_file", ENVIRONMENT),
    ("load_delivery_milestones", ENVIRONMENT),
    // GitHub delivery plan (GDP-github-delivery-plan.md).
    ("load_github_delivery_plan", ENVIRONMENT),
    ("apply_github_delivery_edit", ENVIRONMENT),
    ("read_github_plan_issue", ENVIRONMENT),
    // Factory settings (FOR-factory-orchestrator.md FOR-FR-KQRA) and HLD index (HLI-hld-index.md).
    ("get_factory_settings", ENVIRONMENT),
    ("set_factory_settings", ENVIRONMENT),
    ("list_maintainer_actions", ENVIRONMENT),
    ("load_hld_index", ENVIRONMENT),
    ("load_hld_trace", ENVIRONMENT),
    ("load_hld_gaps", ENVIRONMENT),
    ("decide_hld_part", ENVIRONMENT),
    ("preview_hld_conversion", ENVIRONMENT),
    ("apply_hld_conversion", ENVIRONMENT),
    // The orchestrator (FOR-factory-orchestrator.md), the decision inbox
    // (DIB-decision-inbox.md), and spend and limits (SPL-spend-and-limits.md).
    ("get_factory_state", ENVIRONMENT),
    ("get_factory_brief", ENVIRONMENT),
    ("mark_factory_brief_seen", ENVIRONMENT),
    ("set_factory_focus", ENVIRONMENT),
    ("decide_focus_proposal", ENVIRONMENT),
    ("approve_factory_item", ENVIRONMENT),
    ("revoke_factory_approval", ENVIRONMENT),
    ("get_ready_effect", ENVIRONMENT),
    ("link_task_text", ENVIRONMENT),
    ("add_feature_tasks", ENVIRONMENT),
    ("go_feature_tasks", ENVIRONMENT),
    ("preview_factory_go", ENVIRONMENT),
    ("go_factory", ENVIRONMENT),
    ("set_factory_shelf", ENVIRONMENT),
    ("set_factory_merge_rule", ENVIRONMENT),
    ("merge_factory_item", ENVIRONMENT),
    ("get_run_change_facts", ENVIRONMENT),
    ("add_factory_adhoc_item", ENVIRONMENT),
    ("set_factory_autonomy", ENVIRONMENT),
    ("start_factory_runs", ENVIRONMENT),
    ("release_factory_hold", ENVIRONMENT),
    ("restart_factory_item", ENVIRONMENT),
    ("send_back_factory_item", ENVIRONMENT),
    ("pause_factory", ENVIRONMENT),
    ("resume_factory", ENVIRONMENT),
    ("set_factory_item_profile", ENVIRONMENT),
    ("load_feature_stories", ENVIRONMENT),
    ("load_task_coverage", ENVIRONMENT),
    ("preview_queue_change", ENVIRONMENT),
    ("apply_queue_change", ENVIRONMENT),
    ("decide_queue_proposal", ENVIRONMENT),
    ("list_factory_inbox", ENVIRONMENT),
    ("accept_inbox_recommendations", ENVIRONMENT),
    ("reject_inbox_item", ENVIRONMENT),
    ("load_factory_spend", ENVIRONMENT),
    ("set_factory_limit", ENVIRONMENT),
    ("open_factory_discussion", ENVIRONMENT),
    ("start_reconcile", ENVIRONMENT),
    ("start_drift_check", ENVIRONMENT),
    ("list_drift_checks", ENVIRONMENT),
    ("read_drift_check", ENVIRONMENT),
    ("decide_drift", ENVIRONMENT),
    ("question_drift", ENVIRONMENT),
    ("undo_drift", ENVIRONMENT),
    ("plan_drift_work", ENVIRONMENT),
    ("rewrite_drift", ENVIRONMENT),
    ("get_intake_request", ENVIRONMENT),
    ("list_reconcile_findings", ENVIRONMENT),
    ("dismiss_reconcile_finding", ENVIRONMENT),
    ("open_tracker_link", ENVIRONMENT),
    // Held project close / application quit (SNV-FR-25 / SNV-FR-26 / EDT-FR-33).
    ("close_project", BOTH),
    ("finish_exit", LAPTOP),
    ("resolve_project_at_path", BOTH),
    ("resolve_project_from_git_url", BOTH),
    ("resolve_new_project", BOTH),
    ("list_project_windows", LAPTOP),
    ("current_project_window", LAPTOP),
    ("attach_project_to_window", LAPTOP),
    ("detach_project_from_window", LAPTOP),
    ("open_project_window", LAPTOP),
    ("activate_project_window", LAPTOP),
    ("request_project_window_close", LAPTOP),
    ("close_project_window", LAPTOP),
    ("set_project_window_attention", LAPTOP),
    // File -> Save / Save All enablement (SNV-FR-28 / SNV-FR-30).
    ("set_save_menu_state", LAPTOP),
    // Edit -> Find / Find & Replace enablement (SNV-FR-43).
    ("set_find_menu_state", LAPTOP),
    // Window -> Zoom check marks and enablement (SNV-FR-QHMA / SNV-FR-IPCN).
    ("set_zoom_menu_state", LAPTOP),
    // The due reminders (PST-project-storage.md).
    ("list_due_reminders", ENVIRONMENT),
    // Commits panel (CHC-changes.md / CHG-changes.md).
    ("list_uncommitted_changes", ENVIRONMENT),
    ("list_branch_changes", ENVIRONMENT),
    ("get_default_branch", ENVIRONMENT),
    ("list_comparison_branches", ENVIRONMENT),
    // Uncommitted diff totals for the status bar (CHC-FR-21 / STB-FR-25).
    ("get_uncommitted_diff_totals", ENVIRONMENT),
    // Diff payload for the Commits panel's Diff tab (GTC-git.md).
    ("get_diff", ENVIRONMENT),
    // Whole-file revisions for the Diff tab's side-by-side, final, and rich
    // modes (GTC-FR-16 / DFV-FR-25).
    ("get_file_revisions", ENVIRONMENT),
    // Commits panel state, project-local scope (PSS-project-settings-storage.md).
    ("load_changes_panel_state", ENVIRONMENT),
    ("save_changes_panel_state", ENVIRONMENT),
    // Library panel state, project-local scope (PSS-FR-18 / LIB-FR-14).
    ("load_library_panel_state", ENVIRONMENT),
    ("save_library_panel_state", ENVIRONMENT),
    // Notes panel state, project-local scope (PSS-FR-19 / NTS-FR-09 / NTS-FR-13).
    ("load_tasks_panel_state", ENVIRONMENT),
    ("save_tasks_panel_state", ENVIRONMENT),
    // Docker-in-Docker settings, project-local scope (PSS-FR-DIND / SET-FR-NXDV).
    ("load_docker_in_docker_settings", ENVIRONMENT),
    ("save_docker_in_docker_settings", ENVIRONMENT),
    ("load_agent_environment", ENVIRONMENT),
    ("save_agent_environment", ENVIRONMENT),
    ("list_devcontainer_configs", ENVIRONMENT),
    ("create_devcontainer_config", ENVIRONMENT),
    ("add_devcontainer_agent_feature", ENVIRONMENT),
    ("build_devcontainer", ENVIRONMENT),
    ("cancel_devcontainer_build", ENVIRONMENT),
    ("load_devcontainer_build_in_flight", ENVIRONMENT),
    ("load_devcontainer_cli", ENVIRONMENT),
    ("save_devcontainer_cli", ENVIRONMENT),
    ("verify_devcontainer_cli", ENVIRONMENT),
    ("detect_devcontainer_cli", ENVIRONMENT),
    ("load_notes_panel_state", ENVIRONMENT),
    ("save_notes_panel_state", ENVIRONMENT),
    // Notes (NTC-notes-storage.md / NTS-notes.md).
    ("list_notes_for_entity", ENVIRONMENT),
    ("list_project_notes", ENVIRONMENT),
    ("list_all_notes", ENVIRONMENT),
    ("create_note", ENVIRONMENT),
    ("update_note", ENVIRONMENT),
    ("delete_note", ENVIRONMENT),
    // Comments (CMS-comments-storage.md / CMT-comments.md).
    ("list_discussions", ENVIRONMENT),
    ("list_all_discussions", ENVIRONMENT),
    // TPL-conversation-topics.md, CTL-conversation-timeline.md.
    ("list_open_topics", ENVIRONMENT),
    ("drop_conversation_topic", ENVIRONMENT),
    ("load_conversation_timeline", ENVIRONMENT),
    ("read_discussion_page", ENVIRONMENT),
    ("list_decisions", ENVIRONMENT),
    ("read_discussion", ENVIRONMENT),
    ("open_discussion", ENVIRONMENT),
    ("get_or_create_note_discussion", ENVIRONMENT),
    ("find_map_discussion", ENVIRONMENT),
    ("open_map_discussion", ENVIRONMENT),
    ("list_map_discussions", ENVIRONMENT),
    ("list_map_plan_proposals", ENVIRONMENT),
    ("accept_map_plan_row", ENVIRONMENT),
    ("reject_map_plan_row", ENVIRONMENT),
    ("reject_map_plan_rows", ENVIRONMENT),
    ("reopen_map_plan_row", ENVIRONMENT),
    ("request_map_plan_reprepare", ENVIRONMENT),
    ("read_map_plan_catalog", ENVIRONMENT),
    ("retry_map_plan_row", ENVIRONMENT),
    ("hold_map_plan_follow_up", ENVIRONMENT),
    ("release_map_plan_follow_up", ENVIRONMENT),
    ("add_comment", ENVIRONMENT),
    ("set_discussion_resolution", ENVIRONMENT),
    ("reanchor_discussion_fragment", ENVIRONMENT),
    ("resolve_comment_author_identity", ENVIRONMENT),
    ("read_comment_attachment", ENVIRONMENT),
    // The discussion question set an agent records and the author answers
    // (CMS-FR-JWVH / CMS-FR-TXRB). `reserve_discussion_question_set` is
    // deliberately absent: no frontend call creates a set (CMS-FR-EKUP).
    ("read_discussion_question_set", ENVIRONMENT),
    ("submit_discussion_question_answers", ENVIRONMENT),
    // Git branches (GTC-git.md GTC-FR-07).
    ("list_branches", ENVIRONMENT),
    ("list_commit_history", ENVIRONMENT),
    ("list_commit_files", ENVIRONMENT),
    ("get_commit_file_diff", ENVIRONMENT),
    // HIS-history.md.
    ("list_versions_for_entity", ENVIRONMENT),
    ("load_version_detail", ENVIRONMENT),
    ("restore_version", ENVIRONMENT),
    // GTC-git.md GTC-FR-YQVD / GTC-FR-PYVV.
    ("list_branch_compare_files", ENVIRONMENT),
    ("get_branch_compare_file_diff", ENVIRONMENT),
    ("get_branch_information", ENVIRONMENT),
    ("inspect_branch_deletion", ENVIRONMENT),
    ("delete_branch", ENVIRONMENT),
    ("list_pull_requests", ENVIRONMENT),
    ("create_pull_request", ENVIRONMENT),
    // GTC-git.md GTC-FR-ZHVO.
    ("link_pull_request_issues", ENVIRONMENT),
    ("get_pull_request_head_state", ENVIRONMENT),
    ("get_branch_stack", ENVIRONMENT),
    ("add_branch_to_stack", ENVIRONMENT),
    ("submit_pull_request_to_stack", ENVIRONMENT),
    // GTC-git.md GTC-FR-TTSV / GTC-FR-YWRZ.
    ("get_branch_write_guard", ENVIRONMENT),
    ("confirm_main_branch_write", ENVIRONMENT),
    ("get_pull_request_detail", ENVIRONMENT),
    ("list_pull_request_timeline", ENVIRONMENT),
    // The single working-tree status primitive, which the graduation start
    // preflight is read from (GTC-FR-29 / GSU-FR-MLEJ).
    ("get_working_tree_status", ENVIRONMENT),
    // The path-scoped commit the application makes (GTC-FR-19 / CMW-FR-07).
    ("commit_paths", ENVIRONMENT),
    // The path-scoped rollback the Commits panel performs (GTC-FR-23 /
    // CHG-FR-62).
    ("rollback_paths", ENVIRONMENT),
    // Whether the branch holds commits the remote does not (GTC-FR-21 /
    // CHG-FR-37).
    ("get_upstream_sync_state", ENVIRONMENT),
    // The push both the Git panel and the Commits panel perform (GTC-FR-22).
    ("push_current_branch", ENVIRONMENT),
    // The push of a named branch the Create a PR window performs (GTC-FR-RZNQ).
    ("push_branch", ENVIRONMENT),
    // The pull of the active worktree's branch, and the join of a diverged
    // one (GTC-FR-QHMT / GTC-FR-NJUY).
    ("pull_current_branch", ENVIRONMENT),
    ("reconcile_pull", ENVIRONMENT),
    ("get_default_branch_update", ENVIRONMENT),
    ("update_from_default_branch", ENVIRONMENT),
    // Worktree context (WTC-worktree-context.md / WTS-worktree-selector.md).
    ("list_worktrees_and_branches", ENVIRONMENT),
    ("get_active_worktree", ENVIRONMENT),
    ("activate_worktree", ENVIRONMENT),
    ("active_root_state", ENVIRONMENT),
    ("leave_gone_worktree", ENVIRONMENT),
    ("check_out_branch_in_active_worktree", ENVIRONMENT),
    ("propose_worktree_path", ENVIRONMENT),
    ("create_worktree", ENVIRONMENT),
    ("refresh_worktrees_and_branches", ENVIRONMENT),
    // Progress reporting (PRG-progress-reporting.md / STB-status-bar.md).
    ("list_in_flight_operations", ENVIRONMENT),
    // OS notification delivery (NTD-notification-delivery.md / NTF-notifications.md).
    ("get_notification_permission", LAPTOP),
    ("request_notification_permission", LAPTOP),
    ("post_notification", LAPTOP),
    ("withdraw_notification", LAPTOP),
    ("withdraw_all_notifications", LAPTOP),
    // Project-public config, incl. the line-ending convention (PSS-FR-17).
    ("load_project_config", ENVIRONMENT),
    ("save_project_config", ENVIRONMENT),
    // Universal search (SCC-search.md / SCH-search.md).
    ("start_search", ENVIRONMENT),
    ("cancel_search", ENVIRONMENT),
    // Routing hint for an id the UI is about to open (PST-FR-08 / PST-FR-24).
    ("open_artifact_by_id", ENVIRONMENT),
    ("check_paths_exist", ENVIRONMENT),
    // GitHub tokens (GTS-github-token-storage.md / GHA-github-authentication.md).
    ("list_github_tokens", ENVIRONMENT),
    ("add_github_token", ENVIRONMENT),
    ("validate_github_token", ENVIRONMENT),
    ("rename_github_token", ENVIRONMENT),
    ("remove_github_token", ENVIRONMENT),
    ("open_github_token_creation_page", ENVIRONMENT),
    ("get_project_github_token_binding", ENVIRONMENT),
    ("set_project_github_token_binding", ENVIRONMENT),
    // GitHub Apps for agents (GAC-github-app-credential.md).
    ("list_github_apps", ENVIRONMENT),
    ("add_github_app", ENVIRONMENT),
    ("verify_github_app", ENVIRONMENT),
    ("rename_github_app", ENVIRONMENT),
    ("remove_github_app", ENVIRONMENT),
    // Agentic integrations (AIC-agentic-integrations.md / AII-ai-integrations.md).
    // `resolve_agentic_invocation` is deliberately absent: it is the read path
    // for an actual invocation and must stay unreachable from the frontend
    // (AIC-FR-19).
    ("list_agentic_integrations", ENVIRONMENT),
    ("detect_agentic_cli_binary", ENVIRONMENT),
    ("verify_agentic_integration", ENVIRONMENT),
    ("set_agentic_integration_model", ENVIRONMENT),
    ("set_agentic_integration_effort", ENVIRONMENT),
    ("set_active_agentic_integration", ENVIRONMENT),
    ("clear_agentic_integration", ENVIRONMENT),
    ("get_project_agentic_integration", ENVIRONMENT),
    ("set_project_agentic_integration", ENVIRONMENT),
    ("get_project_agentic_stage_integrations", ENVIRONMENT),
    ("set_project_agentic_stage_integration", ENVIRONMENT),
    // Protocol agent backends (PAB-protocol-agent-backends.md).
    // `resolve_protocol_backend_launch` is deliberately absent: it hands out a
    // bearer secret (PAB-FR-OGPT).
    ("list_protocol_backends", ENVIRONMENT),
    ("verify_protocol_backend", ENVIRONMENT),
    ("update_protocol_backend_settings", ENVIRONMENT),
    ("remove_protocol_backend", ENVIRONMENT),
    // Docker backend (GSS-global-settings-storage.md GSS-FR-35..GSS-FR-40 /
    // GLS-global-settings.md GLS-FR-29..GLS-FR-31). `resolve_docker_backend` is
    // deliberately absent for the same reason `resolve_agentic_invocation` is:
    // it is the read path for an actual Docker operation and must stay
    // unreachable from the frontend (GSS-FR-40).
    ("load_project_docker_images", ENVIRONMENT),
    // OpenSpec mode (OSM-openspec-mode.md OSM-FR-YXUC).
    ("get_openspec_status", ENVIRONMENT),
    ("read_openspec_change", ENVIRONMENT),
    // OSM-FR-PEAK.
    ("read_apply_progress", ENVIRONMENT),
    // OSI-openspec-spec-index.md OSI-FR-OSWD.
    ("load_specification_map", ENVIRONMENT),
    ("save_project_vendor_image", ENVIRONMENT),
    ("build_project_vendor_image", ENVIRONMENT),
    ("cancel_project_vendor_image_build", ENVIRONMENT),
    ("load_project_image_build_in_flight", ENVIRONMENT),
    ("load_docker_backend", ENVIRONMENT),
    ("save_docker_backend", ENVIRONMENT),
    ("detect_docker_cli_binary", ENVIRONMENT),
    ("verify_docker_backend", ENVIRONMENT),
    // Remote connectivity (GSS-global-settings-storage.md GSS-FR-ZKQT..GSS-FR-TXAO
    // / GLS-global-settings.md GLS-FR-KVNP..GLS-FR-XDUJ). The store holds no
    // `SYNTHESIS_SERVER_TOKEN` and no private key, so no command here reads or
    // writes one (GSS-FR-VMRB).
    ("load_isolation_settings", ENVIRONMENT),
    ("save_isolation_settings", ENVIRONMENT),
    ("load_relay_endpoint", LAPTOP),
    ("save_relay_endpoint", LAPTOP),
    ("verify_relay_endpoint", LAPTOP),
    // AI API integrations (AAP-ai-api-integrations.md / AII-ai-integrations.md).
    // `resolve_ai_api_call` is deliberately absent for the same reason: it
    // hands out an endpoint and the key to call it with (AAP-FR-19).
    ("list_ai_api_integrations", ENVIRONMENT),
    ("list_ai_api_catalogs", ENVIRONMENT),
    ("get_active_ai_api_catalog", ENVIRONMENT),
    ("verify_ai_api_integration", ENVIRONMENT),
    ("set_ai_api_model", ENVIRONMENT),
    ("set_ai_api_reasoning", ENVIRONMENT),
    ("set_ai_api_turn_timeout", ENVIRONMENT),
    ("set_ai_api_max_output_tokens", ENVIRONMENT),
    ("set_ai_api_max_context_size", ENVIRONMENT),
    ("check_ai_api_model_images", ENVIRONMENT),
    ("list_ai_api_model_image_checks", ENVIRONMENT),
    ("set_ai_api_model_images_enabled", ENVIRONMENT),
    ("set_active_ai_api_integration", ENVIRONMENT),
    ("clear_ai_api_integration", ENVIRONMENT),
    ("get_project_ai_api_integration", ENVIRONMENT),
    ("set_project_ai_api_integration", ENVIRONMENT),
    // Conversational agents (AGR-agent-registry.md / AGT-agents.md).
    // `resolve_project_agent` is deliberately absent: it is the read path a
    // dispatch takes and must stay unreachable from the frontend (AGR-FR-18).
    ("list_personal_agents", ENVIRONMENT),
    ("list_project_skills", ENVIRONMENT),
    ("list_project_agents", ENVIRONMENT),
    ("create_agent", ENVIRONMENT),
    ("regenerate_agent_card", ENVIRONMENT),
    ("update_agent", ENVIRONMENT),
    ("load_default_agent", ENVIRONMENT),
    ("save_default_background_model", ENVIRONMENT),
    ("save_project_default_model", ENVIRONMENT),
    // The memory of the default agent (MEM-agent-memory.md).
    ("list_agent_memory", ENVIRONMENT),
    ("save_agent_memory_entry", ENVIRONMENT),
    ("pin_agent_memory_entry", ENVIRONMENT),
    ("confirm_agent_memory_entry", ENVIRONMENT),
    ("export_agent_memory", BOTH),
    ("preview_agent_memory_import", ENVIRONMENT),
    ("import_agent_memory", ENVIRONMENT),
    ("undo_agent_memory_import", ENVIRONMENT),
    ("erase_agent_memory", ENVIRONMENT),
    ("list_agent_memory_events", ENVIRONMENT),
    ("undo_agent_memory_change", ENVIRONMENT),
    ("list_agent_dreams", ENVIRONMENT),
    ("retire_agent_memory_entry", ENVIRONMENT),
    ("load_agent_memory_settings", ENVIRONMENT),
    ("save_agent_memory_settings", ENVIRONMENT),
    ("delete_agent", ENVIRONMENT),
    // Agent conversations (AGC-agent-conversations.md / CMT-comments.md).
    // `build_input` and the completion seam are likewise absent: one reads the
    // material under discussion, the other reaches a model with a key
    // (CVL-FR-11).
    ("dispatch_agent_turn", ENVIRONMENT),
    ("dispatch_agent_group", ENVIRONMENT),
    ("load_agent_group_settings", ENVIRONMENT),
    ("save_agent_group_settings", ENVIRONMENT),
    ("list_delegations", ENVIRONMENT),
    ("cancel_delegated_task", ENVIRONMENT),
    ("cancel_delegation", ENVIRONMENT),
    ("list_remote_agent_addresses", ENVIRONMENT),
    ("add_remote_agent_address", ENVIRONMENT),
    ("update_remote_agent_address", ENVIRONMENT),
    ("remove_remote_agent_address", ENVIRONMENT),
    ("refresh_remote_agents", ENVIRONMENT),
    ("trust_remote_agent_address", ENVIRONMENT),
    ("set_remote_agent_token", ENVIRONMENT),
    ("clear_remote_agent_token", ENVIRONMENT),
    ("set_remote_agent_setting", ENVIRONMENT),
    ("set_remote_conversation", ENVIRONMENT),
    ("accept_remote_conversation_level", ENVIRONMENT),
    ("approve_remote_message", ENVIRONMENT),
    ("refuse_remote_message", ENVIRONMENT),
    ("save_remote_file", BOTH),
    ("load_delegation_settings", ENVIRONMENT),
    ("save_delegation_settings", ENVIRONMENT),
    ("dispatch_speech_turn", ENVIRONMENT),
    ("steer_speech_turn", ENVIRONMENT),
    ("end_speech_turn", ENVIRONMENT),
    ("cancel_agent_turn", ENVIRONMENT),
    ("translate_voice_transcript", ENVIRONMENT),
    ("write_voice_progress_update", ENVIRONMENT),
    ("list_agent_turns", ENVIRONMENT),
    ("estimate_discussion_context", ENVIRONMENT),
    ("list_recoverable_agent_turn_failures", ENVIRONMENT),
    ("list_agent_turn_image_notices", ENVIRONMENT),
    ("retry_agent_turn", ENVIRONMENT),
    // Documents (DCL-documents-collection.md). Document tools are absent: they
    // are agent tools and have no Tauri reach (SDT-FR-LNNL, GDT-FR-LITM).
    ("list_documents", ENVIRONMENT),
    ("pick_document_sources", ENVIRONMENT),
    ("remove_document_source", ENVIRONMENT),
    ("read_document", ENVIRONMENT),
    ("read_document_pdf", ENVIRONMENT),
    ("export_document", BOTH),
    ("list_export_calm_sources", ENVIRONMENT),
    // DXP-FR-KQWT: the destination is on the computer of the author.
    ("load_export_preference", LAPTOP),
    ("save_export_preference", LAPTOP),
    ("check_export_destination", LAPTOP),
    // DXP-FR-NXGQ / DXP-FR-LHAG: the export requests of an agent.
    ("get_export_request", ENVIRONMENT),
    ("resolve_export_request", ENVIRONMENT),
    ("get_agent_surface", ENVIRONMENT),
    ("submit_surface_action", ENVIRONMENT),
    ("read_surface_media", ENVIRONMENT),
    ("save_surface_document", ENVIRONMENT),
    // Document images (DIM-document-images.md).
    ("read_document_image", ENVIRONMENT),
    // Embeddings index (EMB-embeddings-index.md).
    ("load_embeddings_settings", ENVIRONMENT),
    ("save_embeddings_settings", ENVIRONMENT),
    // Document size limit (GSS-global-settings-storage.md GSS-FR-PCTL).
    ("load_document_limit_percent", ENVIRONMENT),
    ("save_document_limit_percent", ENVIRONMENT),
    // History size limit (GSS-global-settings-storage.md GSS-FR-USGD).
    ("load_history_limit_percent", ENVIRONMENT),
    ("save_history_limit_percent", ENVIRONMENT),
    // Extracted text limit (GSS-global-settings-storage.md GSS-FR-IRYZ).
    ("load_extracted_text_limit_kb", ENVIRONMENT),
    ("save_extracted_text_limit_kb", ENVIRONMENT),
    ("list_embedding_models", ENVIRONMENT),
    ("retry_embeddings_model_download", ENVIRONMENT),
    ("load_project_embeddings_mode", ENVIRONMENT),
    ("save_project_embeddings_mode", ENVIRONMENT),
    ("get_embeddings_status", ENVIRONMENT),
    ("start_reindex", ENVIRONMENT),
    ("get_ticket_search_state", ENVIRONMENT),
    ("set_ticket_search_enabled", ENVIRONMENT),
    ("open_indexed_ticket", ENVIRONMENT),
    // Model downgrade suppressions (GSS-global-settings-storage.md GSS-FR-PCPW, GSS-FR-UUET).
    ("load_model_downgrade_suppressions", ENVIRONMENT),
    ("save_model_downgrade_suppression", ENVIRONMENT),
    // MCP servers (MCS-mcp-server-connections.md contract surface).
    ("list_external_connections", ENVIRONMENT),
    ("create_external_connection", ENVIRONMENT),
    ("remove_external_connection", ENVIRONMENT),
    ("save_current_external_port", ENVIRONMENT),
    ("list_mcp_servers", ENVIRONMENT),
    ("save_mcp_server", ENVIRONMENT),
    ("remove_mcp_server", ENVIRONMENT),
    ("set_mcp_server_secret", ENVIRONMENT),
    ("clear_mcp_server_secret", ENVIRONMENT),
    ("trust_mcp_server", ENVIRONMENT),
    ("test_mcp_server", ENVIRONMENT),
    ("reconnect_mcp_server", ENVIRONMENT),
    ("start_mcp_sign_in", ENVIRONMENT),
    ("cancel_mcp_sign_in", ENVIRONMENT),
    ("sign_out_mcp_server", ENVIRONMENT),
    ("set_mcp_server_enabled", ENVIRONMENT),
    // CPV-compute-providers.md.
    ("list_compute_providers", ENVIRONMENT),
    ("save_compute_provider", ENVIRONMENT),
    ("quote_compute_provider", ENVIRONMENT),
    ("save_ssh_config_host", ENVIRONMENT),
    ("list_host_sources", ENVIRONMENT),
    ("install_host_tools", ENVIRONMENT),
    // The browser and the AWS configuration are on the laptop (AWP-FR-MSRG).
    ("list_aws_sign_ins", LAPTOP),
    ("remove_compute_provider", ENVIRONMENT),
    ("test_compute_provider", ENVIRONMENT),
    ("confirm_compute_host_key", ENVIRONMENT),
    ("confirm_compute_spend", ENVIRONMENT),
    ("list_compute_server_types", ENVIRONMENT),
    ("start_compute_sign_in", ENVIRONMENT),
    ("cancel_compute_sign_in", ENVIRONMENT),
    ("list_compute_roles", ENVIRONMENT),
    ("list_compute_machines", ENVIRONMENT),
    ("check_compute_machines", ENVIRONMENT),
    ("forget_compute_machine", ENVIRONMENT),
    ("list_compute_notices", ENVIRONMENT),
    ("destroy_compute_machine", ENVIRONMENT),
    ("list_orphan_machines", ENVIRONMENT),
    ("destroy_orphan_machine", ENVIRONMENT),
    ("list_compute_kinds", ENVIRONMENT),
    ("load_machine_size", ENVIRONMENT),
    ("quote_machine_size", ENVIRONMENT),
    ("save_machine_size", ENVIRONMENT),
    // EXP-executor-pool.md.
    ("load_executor_pool", ENVIRONMENT),
    ("save_executor_pool", ENVIRONMENT),
    ("move_graduation_run", ENVIRONMENT),
];

/// The commands of the service of an environment. The laptop only passes them on,
/// so no handler has them (`environment/service/own.rs`).
pub const SERVICE_COMMANDS: &[&str] = &[
    "environment_status",
    "list_environment_folder",
    "clone_environment_repository",
    "create_environment_folder",
    "resume_environment_project",
    "stop_environment_project",
    "stop_environment",
    "set_environment_secret_mode",
    "reset_environment_secrets",
    "import_environment_settings",
    "check_environment",
    "check_environment_work",
    "list_ended_while_away",
    "create_pairing_code",
    "pair_connected_laptop",
    "list_paired_laptops",
    "remove_paired_laptop",
    "set_direct_connections",
    "make_environment_export",
    "take_environment_export",
];

pub fn is_service_command(name: &str) -> bool {
    SERVICE_COMMANDS.contains(&name) || crate::project_move::ops::COMMANDS.contains(&name)
}

const NAMES: [&str; COMMANDS.len()] = {
    let mut names = [""; COMMANDS.len()];
    let mut at = 0;
    while at < names.len() {
        names[at] = COMMANDS[at].0;
        at += 1;
    }
    names
};

/// The names alone.
pub const COMMAND_NAMES: &[&str] = &NAMES;
