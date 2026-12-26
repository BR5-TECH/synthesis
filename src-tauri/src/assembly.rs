//! What both builds of the backend share: the managed state and the services
//! that start with the process. The desktop application adds its windows and its
//! menus in `lib.rs`. The service of a remote environment adds its connection
//! (`RNV-remote-environments.md` RNV-FR-SVCE).

use tauri::Manager;

use crate::runtime::{AppHandle, AppRuntime};
use crate::*;

/// GTC-FR-YWRZ / GTC-FR-TTSV: the managed write guard, with its session
/// installed for the background writers.
fn main_branch_write_guard() -> git::write_guard::commands::WriteGuardState {
    let state = git::write_guard::commands::WriteGuardState::default();
    git::write_guard::install(state.session());
    state
}

pub(crate) fn with_state(builder: tauri::Builder<AppRuntime>) -> tauri::Builder<AppRuntime> {
    builder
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
        // RNC-remote-connection.md: the remote environments of this laptop.
        .manage(std::sync::Arc::new(environment::laptop::Environments::default()))
        .manage(crate::project_move::Moves::default())
        // MEM-FR-BHBA: the open files of the agent memory.
        .manage(crate::agent_memory::MemoryHost::default())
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
        .manage(menu::SaveMenuItems::<AppRuntime>::default())
        // SNV-FR-43: handles on the Find / Find & Replace items, whose enabled
        // state the frontend drives from the active tab.
        .manage(menu::FindMenuItems::<AppRuntime>::default())
        .manage(menu::ZoomMenuItems::<AppRuntime>::default())
        // SWN-FR-05 / SWN-FR-12: the save sweep the settings window is running,
        // and what it is running it for. Held in memory only — the settings
        // window survives nothing (SWN-FR-04 persists not even its position).
        .manage(settings_window::SettingsWindows::default())
}

/// Start the services that need no window.
pub(crate) fn start_services(handle: &AppHandle) {
    // TRS-FR-RKAW: the watch of each terminal session's target.
    terminals::service::start_watch(handle);
    // VOP-FR-BSNY.
    voice_ai::start_watchdog(handle.clone());
    // AGC-FR-NBZN: the turn builders find a stream's working copy.
    change_proposals::install_stream_lookup(handle.clone());
    // AGC-FR-PEXY: the turn builders read a document of the collection.
    documents::install_text_lookup(handle.clone());
    // CMS-FR-YSRD: the append reads the extracted text limit.
    comments::install_document_hooks(handle.clone());
    // CAR-FR-IFGR: the turn builders read the state of a requested run.
    change_action_requests::install_run_state_lookup(handle.clone());
    // FSA-FR-21: the pre-project instance — `app_data_dir()` and a
    // session temp directory, symlinks refused. It is what serves the
    // recent-projects list and the log buffer before any project root
    // exists; opening a project replaces it with a three-root one.
    if let Err(e) = handle.state::<fs::FsAccessState>().install_pre_project() {
        // Nothing the user can do about this and nowhere to report it
        // yet — the log buffer's own export path depends on the very
        // instance that failed to build. Fail loudly at startup rather
        // than degrade into an application whose every write is refused.
        panic!("synthesis: could not establish filesystem access: {e}");
    }
    // AAP-FR-MXJD: the operating system certificate store is read on
    // every start, off this thread, and the first outbound call waits
    // for the result.
    tls::load_at_start(handle);
    // MCS-FR-NOKX, MCS-FR-KEEF: MCP status changes reach the window and the log.
    mcp::install(handle);
    // EXA-FR-GSGW: the connections of external agents.
    external_agents::install(handle);
    // EMB-FR-VXIS: read the embeddings settings. The model loads, and
    // downloads, only when the Global switch is on.
    embeddings::on_app_started(handle);
    // ASV-FR-20: tell the vault where migration's candidates come
    // from. A keyring enumerates no entry, so the earlier
    // one-entry-per-secret layout can only be found by asking the
    // modules that own secrets what they stored. Installed here rather
    // than run here: migration happens on the first secret operation
    // the process performs, so a launch that never touches a secret
    // never asks the OS keychain to authenticate.
    let vault = secret_vault::global();
    vault.install_log_sink(handle.clone());
    let store_handle = handle.clone();
    vault.set_candidate_source(Box::new(move || {
        let store = store_handle.state::<global_settings::GlobalSettingsStore>();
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
    // PST-FR-36: the application-wide Dashboard refresh timer. Started
    // here rather than when a project opens, and never stopped until the
    // application quits: it runs whether or not a project is open and
    // whether or not a Dashboard tab exists anywhere, and a project
    // opened later is picked up by the next tick without a restart.
    dashboard::start_refresh_timer(handle);
    // GHP-FR-JDMU: a change of the project token refreshes the
    // publication metadata cache.
    github_publication::metadata_refresh::listen_for_token_changes(handle);
    // FOR-FR-MDXF: the Factory computes its statuses again on each change of a source.
    factory::orchestrator::recompute::listen(handle);
    // MNT-FR-CDWI: a turn that hangs makes no event, so a timer looks at it.
    factory::maintainer::wake::start_timer(handle);
    // RPR-FR-ZGIX: the pull requests are read also while no window is open.
    graduation::start_pull_request_timer(handle);
    // CPV-FR-ORPH, CPV-FR-HBEA: the orphan scan and the VM timer.
    compute::commands::start(handle);
    // CLH-FR-AHML, CLH-FR-RXVQ: the deletes that wait, and the VMs with no record.
    environment::laptop::cloud::start(handle);
}
