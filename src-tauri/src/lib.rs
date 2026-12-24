//! Synthesis backend library crate (`synthesis_lib`).
//!
//! `lib.rs` is the Tauri-facing assembly layer: it declares the domain modules,
//! registers managed state and the command handler, installs the native menu,
//! and centers the picker on launch. The actual command logic lives in the
//! domain modules below, each of which owns its state, wire types, helpers, and
//! its own `#[cfg(test)]` block — mirroring the established `fs` / `scanning` /
//! `global_settings` convention.

use tauri::Manager;

pub mod agent_activity;
pub mod agent_conversations;
pub mod agent_groups;
pub mod agent_mcp;
pub mod agent_protocols;
pub mod agent_surfaces;
pub mod agentic;
pub mod agents;
pub mod ai_api;
pub mod ai_openrouter;
pub mod ai_shared;
pub mod artifacts;
pub mod backoff;
pub mod bm25_index;
pub mod change_action_requests;
pub mod change_history;
pub mod change_proposals;
pub mod change_statistics;
pub mod changes;
pub mod child_group;
pub mod command_thread;
pub mod comments;
pub mod compute;
pub mod dashboard;
pub mod delegation;
pub mod delivery;
pub mod devcontainer;
pub mod diagnostics;
pub mod dialog;
pub mod doc_extraction;
pub mod docker;
pub mod document_export;
pub mod documents;
pub mod draft_assets;
pub mod draft_history;
pub mod draft_proposals;
pub mod draft_watcher;
pub mod drafts;
pub mod edit_redirect;
pub mod embeddings;
pub mod external_agents;
pub mod factory;
pub mod flow_delivery;
pub mod flow_overlap;
pub mod flow_validation;
pub mod fonts;
pub mod fs;
pub mod git;
pub mod git_exchange;
pub mod github_apps;
pub mod github_gate;
pub mod github_polling;
pub mod github_publication;
pub mod github_tokens;
pub mod global_settings;
pub mod graduation;
pub mod http;
pub mod http_request;
pub mod implementation_agents;
pub mod isolation;
pub mod layout;
pub mod library;
pub mod logging;
pub mod map_plan;
pub mod mcp;
pub mod menu;
pub mod model_downgrades;
mod navigation_guard;
pub mod new_change_proposals;
pub mod new_draft_proposals;
pub mod notes;
pub mod notifications;
pub mod oauth_redirect;
mod onnx_runtime;
pub mod open_in;
pub mod openspec;
pub mod openspec_archive;
pub mod progress;
pub mod project;
pub mod project_scope;
pub mod project_settings;
pub mod project_windows;
pub mod prompt_proposals;
pub mod prompts;
pub mod protocol_exec;
pub mod relay_endpoint;
pub mod repository_store;
pub mod scanning;
pub mod search;
pub mod secret_vault;
pub mod settings;
pub mod settings_window;
pub mod skills;
pub mod stamp;
pub mod statistics;
pub mod storage_floor;
pub mod streams;
pub mod synthesis_store;
pub mod terminals;
pub mod text_hunks;
pub mod tls;
pub mod tools;
pub mod voice_ai;
pub mod watcher;
pub mod window;
pub mod workspace_state;
pub mod worktree;

/// The canonical list of command names, split out to keep this file under the
/// project's thousand-line rule. `lib_tests.rs` is what reads it.
pub(crate) mod command_names;
#[cfg(test)]
pub(crate) use command_names::COMMAND_NAMES;

/// EAC-FR-NDDZ: where this process was started as the sandbox catalog guard,
/// run the guard and return its exit code. `None` is the application.
#[cfg(target_os = "macos")]
pub fn catalog_guard_main() -> Option<i32> {
    tools::agent_exec::sandbox::catalog_guard::main_from_args()
}

/// TRS-FR-EPDW: where this process was started as the tmux server of the
/// launch agent, it becomes that server, and a failure returns its exit code.
/// `None` is the application.
#[cfg(unix)]
pub fn tmux_server_main() -> Option<i32> {
    terminals::tmux::agent::server_main_from_args()
}

/// GTC-FR-YWRZ / GTC-FR-TTSV: the managed write guard, with its session
/// installed for the background writers.
fn main_branch_write_guard() -> git::write_guard::commands::WriteGuardState {
    let state = git::write_guard::commands::WriteGuardState::default();
    git::write_guard::install(state.session());
    state
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // EMB-FR-KUFM: before any other thread starts.
    embeddings::pin_model_cache_environment();
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        // SNV-FR-GLBN: no window leaves the pages of the application.
        .plugin(navigation_guard::init())
        .plugin(tauri_plugin_dialog::init())
        // FSA-FR-21: the shared filesystem instance every backend module reaches
        // the disk through. Installed in `setup` below — the pre-project
        // instance first, replaced with a three-root one when a project opens.
        .manage(fs::FsAccessState::default())
        .manage(global_settings::GlobalSettingsStore::default())
        // GTS-FR-01 / GTS-FR-04: the OS credential store that holds every
        // GitHub token secret, and the verifier that checks one against GitHub.
        // The registry of descriptions is NOT here — it lives in the
        // user-global store above (GSS-FR-22).
        .manage(github_tokens::GithubTokens::default())
        // CPV-compute-providers.md: the machines of remote runs.
        .manage(compute::commands::ComputeState::default())
        // GAC-FR-SNEK: the vault store of the GitHub App keys, and the kept
        // installation tokens of this process.
        .manage(github_apps::GithubApps::default())
        // GTC-FR-TTSV / GTC-FR-YWRZ: the session memory of the main branch
        // write guard. The background draft-event committer reads the same
        // memory (GTC-FR-TTSV).
        .manage(main_branch_write_guard())
        // AIC-FR-03 / AIC-FR-04: the filesystem probe detection and
        // verification use, and the bounded child-process runner that asks a
        // binary what it is. The registry is NOT here — it lives in the
        // user-global store above (GSS-FR-14).
        .manage(agentic::AgenticIntegrations::default())
        // PAB-protocol-agent-backends.md: the vault store of bearer secrets,
        // the Agent Card fetcher, and the ACP connector of a verification.
        .manage(agent_protocols::ProtocolBackends::default())
        // OSM-openspec-mode.md: the one OpenSpec seam, with its kept CLI check
        // and its slots for CLI processes (OSM-FR-ZNVZ, OSM-FR-QHRV).
        .manage(openspec::OpenSpec::default())
        // VOP-FR-ZSXI, VOP-FR-KBPZ: the vault namespace of provider keys, and
        // the one capture session. The registry lives in the store above.
        .manage(voice_ai::VoiceAi::default())
        // GSS-FR-37 / GSS-FR-38: the filesystem probe, the child-process
        // runner, and the Docker Engine connection the Docker backend commands
        // reach the outside world through, held in state so a test swaps any of
        // them without touching a call site.
        .manage(docker::DockerBackendSeams::default())
        // GSS-FR-HPWE: the probe the relay endpoint verification reads the
        // unauthenticated health answer through, held in state so a test swaps
        // it without touching a call site.
        .manage(relay_endpoint::RelayEndpointSeams::default())
        // PSS-FR-29: the one build a project may have in flight, and the seam
        // that performs it.
        .manage(project_settings::images::ImageBuildRegistry::default())
        .manage(devcontainer::build::DevcontainerBuildRegistry::default())
        .manage(project_settings::ImageBuilderSeam::default())
        .manage(ai_api::AiApiIntegrations::default())
        // AGV-FR-01: one store for every run's activity, alive for the process
        // rather than for a project — a run's narration outlives the project
        // switch that happens while it works.
        .manage(std::sync::Arc::new(agent_activity::ActivityStore::new()))
        .manage(github_publication::GithubIssuesSeam::default())
        // GPP-FR-RAQP: the seam the GitHub Projects client sits behind.
        .manage(github_polling::GithubProjectsSeam::default())
        // GDP-FR-UPXR: the seam the tracker adapter sits behind.
        .manage(delivery::github::adapter::TrackerSeam::default())
        // PWN-FR-SCPE: every store that serves one project lives in the scope of
        // that project, and is made on first use. The scopes hold the turn
        // registry (AGC-FR-23), the graduation state (GRD-FR-BNTC), the
        // sweeper (DAS-FR-14), the publication cache (GHP-FR-IQTK), the
        // polling and delivery state (GPP-FR-DATH, GDP-FR-RJFS), the scan
        // baseline and candidates (ASC-FR-20, ASC-FR-17), the drafts watcher
        // (DRS-FR-42), the dashboard state (PST-FR-37), the progress registry
        // (PRG-FR-02), the indexer (BMI-FR-02), the documents (DCL-FR-QGLH),
        // the embeddings (EMB-FR-RFNF), the search (SCC-FR-12) and the MCP
        // manager (MCS-FR-RXZG).
        .manage(project_scope::ProjectScopes::default())
        // PWN-FR-EKKX: the list of open project windows, in memory only.
        .manage(project_windows::ProjectWindows::default())
        // SNV-FR-26: the answers of the windows to a held quit.
        .manage(menu::ExitGate::default())
        // NTD-notification-delivery.md: what is showing in the OS notification
        // centre, and the platform it is shown through. Two slots rather than
        // one so a test can hold a different sink behind the same registry.
        .manage(notifications::NotificationRegistry::default())
        .manage(notifications::Notifier::default())
        // SNV-FR-28 / SNV-FR-30: handles on the Save / Save All items, whose
        // enabled state the frontend drives for the life of the application.
        .manage(menu::SaveMenuItems::<tauri::Wry>::default())
        // SNV-FR-43: handles on the Find / Find & Replace items, whose enabled
        // state the frontend drives from the active tab.
        .manage(menu::FindMenuItems::<tauri::Wry>::default())
        .manage(menu::ZoomMenuItems::<tauri::Wry>::default())
        // SWN-FR-05 / SWN-FR-12: the save sweep the settings window is running,
        // and what it is running it for. Held in memory only — the settings
        // window survives nothing (SWN-FR-04 persists not even its position).
        .manage(settings_window::SettingsWindows::default())
        .setup(|app| {
            // NTD-FR-DMYR: first, so a click that launched the application
            // reaches the notification delegate.
            notifications::install(app.handle());
            // TRS-FR-RKAW: the watch of each terminal session's target.
            terminals::service::start_watch(app.handle());
            // VOP-FR-BSNY.
            voice_ai::start_watchdog(app.handle().clone());
            // AGC-FR-NBZN: the turn builders find a stream's working copy.
            change_proposals::install_stream_lookup(app.handle().clone());
            // AGC-FR-PEXY: the turn builders read a document of the collection.
            documents::install_text_lookup(app.handle().clone());
            // CMS-FR-YSRD: the append reads the extracted text limit.
            comments::install_document_hooks(app.handle().clone());
            // CAR-FR-IFGR: the turn builders read the state of a requested run.
            change_action_requests::install_run_state_lookup(app.handle().clone());
            // VOP-FR-MNTN: WebKitGTK denies capture without a handler.
            #[cfg(target_os = "linux")]
            voice_ai::linux_media::install(app.handle());
            // FSA-FR-21: the pre-project instance — `app_data_dir()` and a
            // session temp directory, symlinks refused. It is what serves the
            // recent-projects list and the log buffer before any project root
            // exists; opening a project replaces it with a three-root one.
            if let Err(e) = app.state::<fs::FsAccessState>().install_pre_project() {
                // Nothing the user can do about this and nowhere to report it
                // yet — the log buffer's own export path depends on the very
                // instance that failed to build. Fail loudly at startup rather
                // than degrade into an application whose every write is refused.
                panic!("synthesis: could not establish filesystem access: {e}");
            }
            // AAP-FR-MXJD: the operating system certificate store is read on
            // every start, off this thread, and the first outbound call waits
            // for the result.
            tls::load_at_start(app.handle());
            // MCS-FR-NOKX, MCS-FR-KEEF: MCP status changes reach the window and the log.
            mcp::install(app.handle());
            // EXA-FR-GSGW: the connections of external agents.
            external_agents::install(app.handle());
            // EMB-FR-VXIS: read the embeddings settings. The model loads, and
            // downloads, only when the Global switch is on.
            embeddings::on_app_started(app.handle());
            // ASV-FR-20: tell the vault where migration's candidates come
            // from. A keyring enumerates no entry, so the earlier
            // one-entry-per-secret layout can only be found by asking the
            // modules that own secrets what they stored. Installed here rather
            // than run here: migration happens on the first secret operation
            // the process performs, so a launch that never touches a secret
            // never asks the OS keychain to authenticate.
            let vault = secret_vault::global();
            vault.install_log_sink(app.handle().clone());
            let handle = app.handle().clone();
            vault.set_candidate_source(Box::new(move || {
                let store = handle.state::<global_settings::GlobalSettingsStore>();
                let mut candidates = Vec::new();
                if let Ok(records) = store.load_github_token_registry() {
                    candidates.extend(github_tokens::migration_candidates(&records));
                }
                if let Ok((records, _)) = store.load_ai_api_registry() {
                    candidates.extend(ai_api::migration_candidates(&records));
                }
                if let Ok((records, _)) = store.load_agentic_registry() {
                    candidates.extend(agentic::migration_candidates(&records));
                }
                candidates
            }));
            // PPK-FR-12: center the picker window on the active display BEFORE it
            // becomes interactive. The position is never persisted; this
            // computation runs unconditionally on every launch.
            window::center_picker_window(app.handle());
            // SNV-FR-14: install the native Edit menu so OS-level edit
            // accelerators reach the focused webview (EDT-FR-15). Best-effort.
            if let Err(e) = menu::install_app_menu(app) {
                crate::logging::log_warn(
                    app.handle(),
                    &crate::logging::BUFFER,
                    &[crate::logging::Domain::Backend],
                    "the application menu could not be installed",
                    crate::log_fields! { "error" => e.to_string() },
                );
            }
            // PST-FR-36: the application-wide Dashboard refresh timer. Started
            // here rather than when a project opens, and never stopped until the
            // application quits: it runs whether or not a project is open and
            // whether or not a Dashboard tab exists anywhere, and a project
            // opened later is picked up by the next tick without a restart.
            dashboard::start_refresh_timer(app.handle());
            // GHP-FR-JDMU: a change of the project token refreshes the
            // publication metadata cache.
            github_publication::metadata_refresh::listen_for_token_changes(app.handle());
            // FOR-FR-MDXF: the Factory computes its statuses again on each change of a source.
            factory::orchestrator::recompute::listen(app.handle());
            // CPV-FR-ORPH, CPV-FR-HBEA: the orphan scan and the VM timer.
            compute::commands::start(app.handle());
            Ok(())
        })
        // SNV-FR-24 / SNV-FR-25 / SNV-FR-26: route menu activations. New folder,
        // New artifact and Close project reach the frontend via a Tauri event;
        // Exit and Quit hold the application open until the frontend has written
        // its pending changes. Predefined roles (Edit, Window) carry ids we do
        // not own and are ignored here — the OS dispatches them.
        .on_menu_event(|app, event| {
            menu::handle_menu_event(app, event.id().as_ref());
        })
        // SNV-FR-26 / EDT-FR-33: closing the only window quits the application,
        // so it is held here — while the webview still exists to write those
        // changes and to answer. The run loop's own exit request cannot serve:
        // it fires only once the last window is already gone.
        .on_window_event(menu::handle_window_event)
        .invoke_handler(tauri::generate_handler![
            voice_ai::list_voice_ai_integrations,
            voice_ai::verify_voice_ai_integration,
            voice_ai::set_voice_ai_routes,
            voice_ai::set_voice_ai_default_voice,
            voice_ai::set_voice_ai_speech_options,
            voice_ai::set_active_voice_ai_integration,
            voice_ai::clear_voice_ai_integration,
            voice_ai::list_voice_ai_models,
            voice_ai::list_voice_ai_voices,
            voice_ai::start_voice_capture,
            voice_ai::append_voice_capture,
            voice_ai::finish_voice_capture,
            voice_ai::retry_voice_capture,
            voice_ai::cancel_voice_capture,
            voice_ai::speak_voice_segment,
            voice_ai::cancel_voice_speech,
            voice_ai::open_voice_activity_session,
            voice_ai::feed_voice_activity,
            voice_ai::set_voice_activity_gate,
            voice_ai::close_voice_activity_session,
            settings::list_recent_projects,
            project::open_project_at_path,
            project::open_project_from_git_url,
            project::create_project,
            layout::load_layout_preferences,
            layout::save_layout_preferences,
            workspace_state::load_workspace_state,
            workspace_state::save_workspace_state,
            dialog::browse_for_folder,
            dialog::browse_for_file,
            dialog::browse_for_save_path,
            agent_activity::read_agent_activity,
            logging::append_log_records,
            logging::query_logs,
            logging::export_logs,
            window::center_picker,
            settings_window::open_settings_window,
            settings_window::finish_settings_close,
            settings_window::get_settings_window_context,
            settings::load_app_preferences,
            settings::save_app_preferences,
            fonts::list_system_fonts,
            http_request::send_http_request,
            settings::remove_recent_project,
            settings::clear_recent_projects,
            settings::pin_recent_project,
            settings::unpin_recent_project,
            settings::list_installed_plugins,
            settings::install_plugin,
            settings::uninstall_plugin,
            settings::list_agent_adapters,
            settings::install_adapter,
            library::list_tree_children,
            library::list_tree_path,
            library::filter_project_tree,
            library::list_project_artifacts,
            library::search_project_paths,
            library::existing_project_paths,
            library::rescan_project_tree,
            library::assign_artifact_type,
            library::clear_artifact_type,
            library::delete_path,
            library::rename_path,
            open_in::open_in_system_terminal,
            open_in::reveal_in_file_manager,
            library::copy_path_into_folder,
            library::create_file,
            library::create_folder,
            library::create_typed_file,
            drafts::list_drafts,
            drafts::create_draft,
            drafts::search_drafts,
            drafts::open_draft,
            drafts::rename_draft,
            drafts::set_draft_status,
            drafts::delete_draft,
            statistics::read_draft_statistics,
            statistics::record_draft_editing_interval,
            drafts::load_draft_file_contents,
            drafts::save_draft_file_contents,
            draft_assets::store_draft_image,
            draft_assets::read_draft_image,
            draft_assets::discard_draft_image,
            draft_assets::sweep_draft_assets,
            drafts::create_drafts_folder,
            drafts::rename_drafts_folder,
            drafts::delete_drafts_folder,
            drafts::move_draft_to_folder,
            drafts::move_drafts_folder,
            github_publication::get_draft_publication,
            github_publication::list_publication_remotes,
            github_publication::publish_draft_to_github,
            github_publication::load_publication_metadata,
            github_publication::metadata_refresh::get_publication_metadata_cache,
            github_publication::metadata_refresh::refresh_publication_metadata,
            github_publication::metadata_refresh::take_publication_metadata_startup_failure,
            github_publication::get_github_publication_settings,
            github_publication::set_github_publication_settings,
            github_publication::list_github_issue_types,
            github_publication::retry_draft_publication,
            github_publication::resolve_draft_publication_conflict,
            github_publication::cancel_draft_publication_conflict,
            github_publication::cancel_draft_publication_attempt,
            github_publication::update::update_draft_on_github,
            github_publication::open_publication_issue,
            github_publication::note::get_note_publication_availability,
            github_publication::note::publish_note_to_github,
            github_publication::note::open_publication_repository_issue,
            // GitHub polling (GPP-github-polling.md).
            github_polling::list_github_projects,
            github_polling::list_github_project_statuses,
            github_polling::get_github_polling_state,
            github_polling::set_github_polling_settings,
            github_polling::poll_github_ready_tasks,
            github_polling::claim_github_task,
            github_polling::retry_github_claim,
            github_polling::acknowledge_github_claim,
            github_polling::open_github_task_issue,
            streams::create_work_stream,
            streams::list_work_streams,
            terminals::commands::list_terminal_targets,
            terminals::commands::list_terminals,
            terminals::commands::terminal_persistence_status,
            diagnostics::commands::run_diagnostics,
            terminals::commands::open_login_items,
            terminals::commands::create_terminal,
            terminals::commands::attach_terminal,
            terminals::commands::detach_terminal,
            terminals::commands::write_terminal_input,
            terminals::commands::save_terminal_paste_image,
            terminals::commands::resize_terminal,
            terminals::commands::acknowledge_terminal_output,
            terminals::commands::set_terminal_pinned,
            terminals::commands::set_terminal_label,
            terminals::commands::set_terminal_theme,
            terminals::commands::close_terminal,
            edit_redirect::get_edit_redirect,
            edit_redirect::set_edit_redirect,
            edit_redirect::clear_edit_redirect,
            streams::list_removed_work_streams,
            streams::dismiss_removed_work_stream,
            streams::get_work_stream,
            streams::update_work_stream,
            streams::get_work_stream_update,
            streams::answer_work_stream_update_escalation,
            streams::retry_work_stream_update,
            streams::clear_work_stream_update,
            streams::cancel_work_stream_update,
            streams::delete_work_stream,
            synthesis_store::commands::get_synthesis_status,
            synthesis_store::commands::retry_synthesis_sync,
            synthesis_store::commands::start_synthesis_migration,
            synthesis_store::commands::remove_old_synthesis_copies,
            synthesis_store::commands::share_drafts,
            streams::get_work_stream_uncommitted_paths,
            graduation::start_graduation,
            graduation::start_direct_graduation,
            graduation::start_change_apply,
            graduation::start_change_rework,
            change_action_requests::list_change_action_requests,
            change_action_requests::confirm_change_action_request,
            change_action_requests::decline_change_action_request,
            graduation::start_pull_request_summary,
            graduation::list_branch_completed_runs,
            graduation::preflight_direct_graduation,
            graduation::list_graduation_queue,
            graduation::get_graduation_run,
            graduation::get_run_pull_request,
            graduation::refresh_run_pull_request,
            graduation::refresh_stream_pull_requests,
            graduation::create_run_pull_request,
            graduation::stop_run_assistance,
            graduation::resume_run_assistance,
            graduation::get_assisted_work_availability,
            graduation::watch_run_pull_requests,
            graduation::get_graduation_capacity,
            graduation::read_graduation_logs,
            graduation::read_graduation_log_rows,
            graduation::read_graduation_log_outline,
            graduation::read_graduation_call_detail,
            graduation::get_draft_graduation,
            graduation::answer_graduation_escalation,
            graduation::answer_graduation_permission,
            graduation::acknowledge_agent_note,
            graduation::create_note_draft,
            graduation::decide_follow_up,
            graduation::steer_graduation_turn,
            graduation::withdraw_graduation_steering,
            graduation::continue_graduation_run,
            graduation::pause_graduation_run,
            graduation::set_graduation_auto_start,
            graduation::reorder_graduation_run,
            graduation::discard_graduation_run,
            graduation::restart_graduation_run,
            graduation::revert_graduation_run,
            graduation::proof::restart_proof_step,
            graduation::proof::read_proof,
            graduation::proof::read_draft_proof,
            graduation::proof::get_draft_proof_status,
            graduation::proof::get_change_proof_status,
            graduation::proof::publish_proof,
            graduation::archive_graduation_run,
            graduation::unarchive_graduation_run,
            draft_history::list_draft_history,
            draft_history::load_draft_history_entry,
            draft_proposals::list_draft_change_proposals,
            draft_proposals::load_draft_change_proposal_hunks,
            draft_proposals::accept_draft_change_hunk,
            draft_proposals::accept_draft_change_hunks,
            draft_proposals::reject_draft_change_hunk,
            draft_proposals::set_draft_change_hunk_discussing,
            draft_proposals::edit_draft_change_hunk,
            draft_proposals::decline_draft_change_proposal,
            new_draft_proposals::list_new_draft_proposals,
            new_draft_proposals::load_new_draft_proposal_body,
            new_draft_proposals::accept_new_draft_proposal,
            new_draft_proposals::reject_new_draft_proposal,
            new_draft_proposals::confirm_draft_decomposition,
            openspec::change_image::read_change_image,
            change_history::list_change_versions,
            change_history::read_change_version,
            change_statistics::read_change_statistics,
            change_statistics::record_change_working_interval,
            new_change_proposals::list_new_change_proposals,
            new_change_proposals::load_new_change_proposal_files,
            new_change_proposals::accept_new_change_proposal,
            new_change_proposals::reject_new_change_proposal,
            new_change_proposals::complete_new_change_decision,
            new_change_proposals::confirm_change_split,
            change_proposals::list_change_edit_proposals,
            change_proposals::load_change_edit_proposal_hunks,
            change_proposals::accept_change_edit_hunk,
            change_proposals::reject_change_edit_hunk,
            change_proposals::set_change_edit_hunk_discussing,
            change_proposals::edit_change_edit_hunk,
            change_proposals::decline_change_edit_proposal,
            change_proposals::complete_change_edit_decision,
            prompt_proposals::list_prompt_change_proposals,
            prompt_proposals::load_prompt_change_proposal_hunks,
            prompt_proposals::accept_prompt_change_hunk,
            prompt_proposals::accept_prompt_change_hunks,
            prompt_proposals::reject_prompt_change_hunk,
            prompt_proposals::set_prompt_change_hunk_discussing,
            prompt_proposals::edit_prompt_change_hunk,
            prompt_proposals::decline_prompt_change_proposal,
            prompt_proposals::complete_prompt_change_decision,
            artifacts::load_artifact_contents_by_id,
            artifacts::save_artifact_contents,
            flow_validation::validate_flow_document,
            flow_delivery::load_flow_delivery_state,
            flow_delivery::find_flow_items_for_draft,
            flow_overlap::analyze_flow_overlap,
            delivery::machine_state::commands::load_delivery_layout,
            delivery::machine_state::commands::save_delivery_layout,
            delivery::machine_state::commands::load_delivery_view,
            delivery::machine_state::commands::save_delivery_view,
            delivery::source::get_delivery_settings,
            delivery::source::set_delivery_settings,
            delivery::source::get_delivery_source,
            delivery::source::publish::publish_delivery_to_github,
            delivery::source::export::export_delivery_to_file,
            delivery::source::milestones::load_delivery_milestones,
            delivery::github::load_github_delivery_plan,
            delivery::github::apply_github_delivery_edit,
            delivery::github::read_github_plan_issue,
            factory::commands::get_factory_settings,
            factory::commands::set_factory_settings,
            factory::commands::load_hld_index,
            factory::commands::load_hld_trace,
            factory::commands::load_hld_gaps,
            factory::commands_orchestrator::get_factory_state,
            factory::commands_orchestrator::approve_factory_item,
            factory::commands_orchestrator::revoke_factory_approval,
            factory::commands_orchestrator::get_ready_effect,
            factory::commands_orchestrator::link_change_request,
            factory::commands_orchestrator::create_feature_tasks,
            factory::commands_orchestrator::add_factory_adhoc_item,
            factory::commands_orchestrator::set_factory_autonomy,
            factory::commands_orchestrator::start_factory_runs,
            factory::commands_orchestrator::restart_factory_item,
            factory::commands_orchestrator::send_back_factory_item,
            factory::commands_orchestrator::pause_factory,
            factory::commands_orchestrator::resume_factory,
            factory::commands_orchestrator::set_factory_item_profile,
            factory::commands_orchestrator::load_feature_stories,
            factory::commands_orchestrator::load_task_coverage,
            factory::commands_orchestrator::preview_queue_change,
            factory::commands_orchestrator::apply_queue_change,
            factory::commands_orchestrator::decide_queue_proposal,
            factory::commands_orchestrator::list_factory_inbox,
            factory::commands_orchestrator::load_factory_spend,
            factory::commands_orchestrator::set_factory_limit,
            factory::commands_discussions::open_factory_discussion,
            factory::commands_discussions::get_factory_discussion_context,
            factory::commands_discussions::start_reconcile,
            factory::commands_discussions::list_reconcile_findings,
            factory::commands_discussions::dismiss_reconcile_finding,
            delivery::github::open_tracker_link,
            project::close::close_project,
            menu::finish_exit,
            project::resolve_project_at_path,
            project::resolve_project_from_git_url,
            project::resolve_new_project,
            project_windows::list_project_windows,
            project_windows::current_project_window,
            project_windows::attach_project_to_window,
            project_windows::detach_project_from_window,
            project_windows::open_project_window,
            project_windows::activate_project_window,
            project_windows::request_project_window_close,
            project_windows::close_project_window,
            project_windows::set_project_window_attention,
            menu::set_save_menu_state,
            menu::set_find_menu_state,
            menu::set_zoom_menu_state,
            dashboard::list_recently_edited_artifacts,
            dashboard::list_active_drafts,
            dashboard::list_recent_agent_runs,
            dashboard::list_pending_git_activity,
            dashboard::list_due_reminders,
            dashboard::list_project_health_signals,
            changes::list_uncommitted_changes,
            changes::list_branch_changes,
            changes::get_default_branch,
            changes::list_comparison_branches,
            changes::get_uncommitted_diff_totals,
            git::get_diff,
            git::get_file_revisions,
            project_settings::load_changes_panel_state,
            project_settings::save_changes_panel_state,
            project_settings::load_library_panel_state,
            project_settings::save_library_panel_state,
            project_settings::load_notes_panel_state,
            project_settings::save_notes_panel_state,
            project_settings::load_drafts_panel_state,
            project_settings::save_drafts_panel_state,
            project_settings::load_docker_in_docker_settings,
            project_settings::save_docker_in_docker_settings,
            devcontainer::commands::load_agent_environment,
            devcontainer::commands::save_agent_environment,
            devcontainer::commands::list_devcontainer_configs,
            devcontainer::commands::create_devcontainer_config,
            devcontainer::commands::add_devcontainer_agent_feature,
            devcontainer::commands::build_devcontainer,
            devcontainer::commands::cancel_devcontainer_build,
            devcontainer::commands::load_devcontainer_build_in_flight,
            devcontainer::commands::load_devcontainer_cli,
            devcontainer::commands::save_devcontainer_cli,
            devcontainer::commands::verify_devcontainer_cli,
            devcontainer::commands::detect_devcontainer_cli,
            notes::list_notes_for_entity,
            notes::list_project_notes,
            notes::list_all_notes,
            notes::create_note,
            notes::update_note,
            notes::delete_note,
            comments::list_discussions,
            comments::list_all_discussions,
            comments::read_discussion,
            comments::open_discussion,
            comments::get_or_create_note_discussion,
            comments::find_map_discussion,
            comments::open_map_discussion,
            comments::list_map_discussions,
            map_plan::list_map_plan_proposals,
            map_plan::accept_map_plan_row,
            map_plan::reject_map_plan_row,
            map_plan::reopen_map_plan_row,
            map_plan::request_map_plan_reprepare,
            map_plan::read_map_plan_catalog,
            map_plan::retry_map_plan_row,
            comments::add_comment,
            comments::set_discussion_resolution,
            comments::reanchor_discussion_fragment,
            comments::resolve_comment_author_identity,
            comments::read_comment_attachment,
            comments::read_discussion_question_set,
            comments::submit_discussion_question_answers,
            git::list_branches,
            git::list_commit_history,
            git::list_commit_files,
            git::get_commit_file_diff,
            git::list_branch_compare_files,
            git::get_branch_compare_file_diff,
            git::get_branch_information,
            git::inspect_branch_deletion,
            git::delete_branch,
            git::list_pull_requests,
            git::create_pull_request,
            git::link_pull_request_issues,
            git::get_pull_request_head_state,
            git::get_branch_stack,
            git::add_branch_to_stack,
            git::submit_pull_request_to_stack,
            git::write_guard::commands::get_branch_write_guard,
            git::write_guard::commands::confirm_main_branch_write,
            git::get_pull_request_detail,
            git::list_pull_request_timeline,
            git::get_working_tree_status,
            git::commit_paths,
            git::rollback_paths,
            git::get_upstream_sync_state,
            git::push_current_branch,
            git::push_branch,
            git::pull_current_branch,
            git::reconcile_pull,
            git::get_default_branch_update,
            git::update_from_default_branch,
            worktree::list_worktrees_and_branches,
            worktree::get_active_worktree,
            worktree::activate_worktree,
            worktree::active_root_state,
            worktree::leave_gone_worktree,
            worktree::check_out_branch_in_active_worktree,
            worktree::propose_worktree_path,
            worktree::create_worktree,
            worktree::refresh_worktrees_and_branches,
            progress::list_in_flight_operations,
            notifications::get_notification_permission,
            notifications::request_notification_permission,
            notifications::post_notification,
            notifications::withdraw_notification,
            notifications::withdraw_all_notifications,
            project_settings::load_project_config,
            project_settings::save_project_config,
            search::start_search,
            search::cancel_search,
            artifacts::open_artifact_by_id,
            artifacts::paths_exist::check_paths_exist,
            github_tokens::list_github_tokens,
            github_tokens::add_github_token,
            github_tokens::validate_github_token,
            github_tokens::rename_github_token,
            github_tokens::remove_github_token,
            github_tokens::open_github_token_creation_page,
            github_tokens::get_project_github_token_binding,
            github_tokens::set_project_github_token_binding,
            github_apps::commands::list_github_apps,
            github_apps::commands::add_github_app,
            github_apps::commands::verify_github_app,
            github_apps::commands::rename_github_app,
            github_apps::commands::remove_github_app,
            agentic::list_agentic_integrations,
            agentic::detect_agentic_cli_binary,
            agentic::verify_agentic_integration,
            agentic::set_agentic_integration_model,
            agentic::set_agentic_integration_effort,
            agentic::set_active_agentic_integration,
            agentic::clear_agentic_integration,
            agentic::get_project_agentic_integration,
            agentic::set_project_agentic_integration,
            agentic::get_project_agentic_stage_integrations,
            agentic::set_project_agentic_stage_integration,
            agent_protocols::list_protocol_backends,
            agent_protocols::verify_protocol_backend,
            agent_protocols::update_protocol_backend_settings,
            agent_protocols::remove_protocol_backend,
            project_settings::load_project_docker_images,
            openspec::get_openspec_status,
            openspec::change::read_openspec_change,
            openspec::apply::read_apply_progress,
            // OSI-openspec-spec-index.md OSI-FR-OSWD.
            openspec::spec_index::load_specification_map,
            project_settings::save_project_vendor_image,
            project_settings::build_project_vendor_image,
            project_settings::cancel_project_vendor_image_build,
            project_settings::load_project_image_build_in_flight,
            docker::load_docker_backend,
            docker::save_docker_backend,
            docker::detect_docker_cli_binary,
            docker::verify_docker_backend,
            // Remote connectivity (GSS-FR-ZKQT..GSS-FR-TXAO /
            // GLS-FR-KVNP..GLS-FR-XDUJ).
            isolation::load_isolation_settings,
            isolation::save_isolation_settings,
            relay_endpoint::load_relay_endpoint,
            relay_endpoint::save_relay_endpoint,
            relay_endpoint::verify_relay_endpoint,
            ai_api::list_ai_api_integrations,
            ai_api::list_ai_api_catalogs,
            ai_api::get_active_ai_api_catalog,
            ai_api::verify_ai_api_integration,
            ai_api::set_ai_api_model,
            ai_api::set_ai_api_reasoning,
            ai_api::set_ai_api_turn_timeout,
            ai_api::set_ai_api_max_output_tokens,
            ai_api::set_ai_api_max_context_size,
            ai_api::check_ai_api_model_images,
            ai_api::list_ai_api_model_image_checks,
            ai_api::set_ai_api_model_images_enabled,
            ai_api::set_active_ai_api_integration,
            ai_api::clear_ai_api_integration,
            ai_api::get_project_ai_api_integration,
            ai_api::set_project_ai_api_integration,
            agents::commands::list_personal_agents,
            skills::list_project_skills,
            agents::commands::list_project_agents,
            agents::commands::create_agent,
            agents::commands::regenerate_agent_card,
            agents::commands::update_agent,
            agents::commands::delete_agent,
            agent_conversations::dispatch_agent_turn,
            agent_conversations::dispatch_agent_group,
            agent_groups::load_agent_group_settings,
            agent_groups::save_agent_group_settings,
            delegation::commands::list_delegations,
            delegation::commands::cancel_delegated_task,
            delegation::commands::cancel_delegation,
            delegation::settings::load_delegation_settings,
            delegation::settings::save_delegation_settings,
            agent_conversations::dispatch_speech_turn,
            agent_conversations::steer_speech_turn,
            agent_conversations::end_speech_turn,
            agent_conversations::cancel_agent_turn,
            agent_conversations::translate_voice_transcript,
            agent_conversations::write_voice_progress_update,
            agent_conversations::list_agent_turns,
            agent_conversations::estimate_discussion_context,
            agent_conversations::list_recoverable_agent_turn_failures,
            agent_conversations::list_agent_turn_image_notices,
            agent_conversations::retry_agent_turn,
            // Documents (DCL-documents-collection.md).
            documents::commands::list_documents,
            documents::commands::pick_document_sources,
            documents::commands::remove_document_source,
            documents::commands::read_document,
            documents::commands::read_document_pdf,
            document_export::commands::export_document,
            document_export::commands::list_export_calm_sources,
            // DXP-FR-NXGQ / DXP-FR-LHAG: the export requests of an agent.
            document_export::requests::get_export_request,
            document_export::requests::resolve_export_request,
            agent_surfaces::commands::get_agent_surface,
            agent_surfaces::commands::submit_surface_action,
            agent_surfaces::commands::read_surface_media,
            // Embeddings index (EMB-embeddings-index.md).
            embeddings::load_embeddings_settings,
            embeddings::save_embeddings_settings,
            global_settings::load_document_limit_percent,
            global_settings::save_document_limit_percent,
            global_settings::load_history_limit_percent,
            global_settings::save_history_limit_percent,
            global_settings::load_extracted_text_limit_kb,
            global_settings::save_extracted_text_limit_kb,
            embeddings::list_embedding_models,
            embeddings::retry_embeddings_model_download,
            embeddings::load_project_embeddings_mode,
            embeddings::save_project_embeddings_mode,
            embeddings::get_embeddings_status,
            embeddings::start_reindex,
            model_downgrades::load_model_downgrade_suppressions,
            model_downgrades::save_model_downgrade_suppression,
            external_agents::commands::list_external_connections,
            external_agents::commands::create_external_connection,
            external_agents::commands::remove_external_connection,
            external_agents::commands::save_current_external_port,
            mcp::commands::list_mcp_servers,
            mcp::commands::save_mcp_server,
            mcp::commands::remove_mcp_server,
            mcp::commands::set_mcp_server_secret,
            mcp::commands::clear_mcp_server_secret,
            mcp::commands::trust_mcp_server,
            mcp::commands::test_mcp_server,
            mcp::commands::reconnect_mcp_server,
            mcp::commands::start_mcp_sign_in,
            mcp::commands::cancel_mcp_sign_in,
            mcp::commands::sign_out_mcp_server,
            mcp::commands::set_mcp_server_enabled,
            compute::commands::list_compute_providers,
            compute::commands::save_compute_provider,
            compute::commands::remove_compute_provider,
            compute::commands::test_compute_provider,
            compute::commands::confirm_compute_host_key,
            compute::commands::confirm_compute_spend,
            compute::commands::list_compute_server_types,
            compute::commands::start_compute_sign_in,
            compute::commands::cancel_compute_sign_in,
            compute::commands::list_compute_roles,
            compute::commands::list_compute_machines,
            compute::commands::check_compute_machines,
            compute::commands::forget_compute_machine,
            compute::commands::list_compute_notices,
            compute::commands::destroy_compute_machine,
            compute::commands::list_orphan_machines,
            compute::commands::destroy_orphan_machine,
            project_settings::execution_target::load_execution_target,
            project_settings::execution_target::save_execution_target,
            compute::size_commands::list_compute_kinds,
            project_settings::machine_sizes::load_machine_size,
            compute::size_commands::quote_machine_size,
            project_settings::machine_sizes::save_machine_size,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        // SNV-FR-26 / EDT-FR-33: last-resort exit interception. Every quit the
        // user can ask for is caught earlier — at the menu item or at
        // `CloseRequested` — while the webview is still alive to write its
        // pending changes; by the time an exit request reaches the run loop the
        // last window is usually already destroyed, and `begin_exit` declines to
        // hold in that state rather than stranding a windowless process. The
        // exit `finish_exit` performs carries a code and passes straight through.
        .run(|app, event| {
            if let tauri::RunEvent::ExitRequested { api, code, .. } = &event {
                if menu::begin_exit(app, &app.state::<menu::ExitGate>(), *code) {
                    api.prevent_exit();
                    return;
                }
                // CPV-FR-HZUP: also on an exit that did not pass through the
                // exit gate. There nobody can answer, so a busy VM stays.
                compute::quit::before_exit(app, compute::quit::Busy::Keep);
                // TRS-FR-OTLH: no terminal process outlives the application.
                terminals::service::end_all(app);
                // EAC-FR-ABHG: every sandbox VM stops on this path too. After
                // `finish_exit` the stop already ran, so this does nothing.
                tools::agent_exec::sandbox::stop_all_before_exit(app);
                // EAC-FR-XPCH: also on an exit that did not pass through the
                // exit gate. After `finish_exit` the registry is empty, so this
                // does nothing.
                tools::agent_exec::live_containers::remove_all_before_exit(app);
                // NTD-FR-12: the exit is going ahead, so the notification centre
                // must not be left holding banners from a process that no longer
                // exists — one of those clicked later would raise a relaunched
                // application with an id it has never heard of (NTD-FR-13).
                // After `prevent_exit` deliberately: a held exit is not an exit,
                // and withdrawing there would clear notifications the author is
                // still able to act on.
                notifications::withdraw_all_on_exit(app);
                // VOP non-functional: application exit ends a VAD session.
                let _ = app.state::<voice_ai::VoiceAi>().end_activity();
                // MCS-FR-QTSW: every MCP session ends, and every stdio server stops.
                mcp::on_exit(app);
            }
        });
}

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;

#[cfg(test)]
mod dev_profile_tests;

#[cfg(test)]
mod native_linkage_tests;
