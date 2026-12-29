//! The remote side of a run: the launch of its turns on the execution target of
//! the project, and what the run shows of it (`../core/REX-remote-execution.md`).

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, Runtime};

use super::{GraduationInterruptionReason, GraduationQueue, GraduationRun, GraduationRunState};
use crate::compute::ledger::EndReason;
use crate::compute::manager::{ComputeManager, Lease};
use crate::compute::registry::{DestroyWhen, ProviderRecord};
use crate::compute::{ComputeError, ERR_PROVIDER_MISSING};
use crate::global_settings::GlobalSettingsStore;
use crate::project_settings::executor_pool::{
    load_executor_pool_from, remote_builds, ImageDelivery, TargetKind,
};
use crate::tools::agent_exec::remote::prepare::{HostImages, ImageWay};
use crate::tools::agent_exec::remote::{end_sessions, RemoteLaunch, RemoteStatus};
use crate::tools::agent_exec::{AgentExecutionError, AgentExecutionRequest, TurnKind};

/// REX-FR-VIEW: what a run shows of its remote target. It holds no secret. The
/// price and the end time of a VM come from the machine list, which stays
/// right after the turn ends.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RemoteRunView {
    pub target: TargetKind,
    pub provider_label: String,
    /// REX-FR-PHAS.
    pub phase: String,
    pub detail: String,
    pub machine_id: Option<String>,
}

/// REX-FR-CKPT.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RemoteCheckpoint {
    pub machine_id: String,
    pub session: String,
}

#[derive(Clone, Default)]
struct Held {
    view: Option<RemoteRunView>,
    checkpoint: Option<RemoteCheckpoint>,
}

/// What this process knows of each run that it dispatched.
static VIEWS: LazyLock<Mutex<HashMap<String, Held>>> = LazyLock::new(Default::default);

fn views() -> MutexGuard<'static, HashMap<String, Held>> {
    VIEWS.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Give one copy of a run the remote state of this process. A run that this
/// process did not dispatch keeps what its record holds.
pub(crate) fn overlay(run: &mut GraduationRun) {
    if let Some(held) = views().get(&run.id) {
        run.remote = held.view.clone();
        run.checkpoint.remote = held.checkpoint.clone();
    }
}

/// Publishes each phase of a remote turn to the run.
struct RunStatus<R: Runtime> {
    app: AppHandle<R>,
    manager: Arc<ComputeManager>,
    project_key: String,
    run_id: String,
    part: String,
    target: TargetKind,
    provider_label: String,
}

impl<R: Runtime> RemoteStatus for RunStatus<R> {
    fn report(&self, phase: &str, detail: &str, lease: Option<&Lease>) {
        {
            let mut views = views();
            let held = views.entry(self.run_id.clone()).or_default();
            let machine_id = lease
                .map(|lease| lease.machine_id.clone())
                .or_else(|| held.view.as_ref().and_then(|view| view.machine_id.clone()));
            let next = RemoteRunView {
                target: self.target,
                provider_label: self.provider_label.clone(),
                phase: phase.to_string(),
                detail: detail.to_string(),
                machine_id,
            };
            if held.view.as_ref() == Some(&next) {
                return;
            }
            held.checkpoint =
                self.manager.ledger.session(&self.project_key, &self.run_id, &self.part).map(
                    |record| RemoteCheckpoint {
                        machine_id: record.machine_id,
                        session: record.session,
                    },
                );
            held.view = Some(next);
        }
        // Written and announced outside the lock, which the overlay takes.
        let _ = super::runs::save_live_fields(&self.app, &self.run_id, "remote_phase");
        crate::compute::commands::announce(&self.app);
    }
}

fn providers_of<R: Runtime>(
    app: &AppHandle<R>,
) -> Option<(Arc<ComputeManager>, Vec<ProviderRecord>)> {
    let manager = crate::compute::commands::manager(app)?;
    let store = app.try_state::<GlobalSettingsStore>()?;
    let providers = manager.registry.list(&store).ok()?;
    Some((manager, providers))
}

/// Whether an exit or a crash of the application stopped the run, and not the
/// author or a failure.
pub(crate) fn stopped_by_the_application(run: &GraduationRun) -> bool {
    run.state == GraduationRunState::Interrupted
        && matches!(
            run.interruption.as_ref().map(|i| i.reason),
            Some(
                GraduationInterruptionReason::ApplicationShutdown
                    | GraduationInterruptionReason::ExecutionAbandoned
            )
        )
}

/// GRD-FR-SVRS: managed by the service of a remote environment. Each run that the
/// end of the process stopped then continues at the next start. It holds whether
/// the credentials of the turns can be read: until then no run starts, also where
/// a laptop with no key opens the project (RNV-FR-STRT).
#[derive(Default)]
pub struct ContinuesByItself {
    allowed: std::sync::atomic::AtomicBool,
    /// Each container that a run left before this time is gone.
    free_before: std::sync::OnceLock<String>,
    /// The runs that this start of the service continued.
    continued: Mutex<std::collections::HashSet<String>>,
}

impl ContinuesByItself {
    /// Whether nobody continues the run yet. The start of the service and a laptop
    /// that opens the project can come together, and a second continue would run
    /// the same turn again.
    pub(super) fn begins(&self, run_id: &str) -> bool {
        self.runs().insert(run_id.to_string())
    }

    /// It did not continue, so the next open of the project tries again.
    pub(super) fn did_not(&self, run_id: &str) {
        self.runs().remove(run_id);
    }

    fn runs(&self) -> MutexGuard<'_, std::collections::HashSet<String>> {
        self.continued.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

// Only the service of an environment has it.
#[cfg(any(feature = "windowless", test))]
impl ContinuesByItself {
    /// `free_before` is the start of the service, where no container of an earlier
    /// one is left.
    pub fn allow(&self, free_before: Option<String>) {
        if let Some(time) = free_before {
            let _ = self.free_before.set(time);
        }
        self.allowed.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

pub(super) fn waits_for_credentials<R: Runtime>(app: &AppHandle<R>) -> bool {
    app.try_state::<ContinuesByItself>()
        .is_some_and(|state| !state.allowed.load(std::sync::atomic::Ordering::SeqCst))
}

#[cfg(any(feature = "windowless", test))]
/// The credentials can be read now. A project that was opened before goes on with
/// its runs. The caller runs in the scope of the project.
pub fn credentials_arrived<R: Runtime>(app: &AppHandle<R>) {
    let Some(queue) = super::queue::project_queue(app) else { return };
    resume_unread(app, &queue);
    super::executors::offer_waiting(app, &queue);
    super::scheduler::dispatch_pending(app);
}

/// RNV-FR-STRT: whether the run rests only on a container that is gone now. The
/// host can stop Docker before the service, which then cannot remove it.
pub(super) fn rests_on_a_gone_container(run: &GraduationRun, free_before: Option<&str>) -> bool {
    let paused = run.interruption.as_ref().is_some_and(|stop| {
        stop.reason == GraduationInterruptionReason::AuthorPause
            && stop.resume_requested_at.is_none()
    });
    let held = run
        .blocker
        .as_ref()
        .is_some_and(|blocker| blocker.code == super::driver::AGENT_CONTAINER_RUNNING);
    matches!(run.state, GraduationRunState::Blocked | GraduationRunState::AwaitingAuthor)
        && held
        && !paused
        // The times have whole seconds. A block of this service comes later: each
        // one takes more than a second of refused removals.
        && free_before.is_some_and(|time| run.updated_at.as_str() <= time)
}

/// The cause of the block is gone, so it is no failed attempt of the run.
fn forget_block<R: Runtime>(app: &AppHandle<R>, run_id: &str) {
    use crate::project_scope::ProjectStores as _;
    let state = app.try_project_store::<super::GraduationState>();
    let _write = state.as_ref().map(|state| state.write_guard());
    if let Ok(mut run) = super::load_run(app, run_id) {
        super::transitions::clear_block_count(&mut run);
        let _ = super::save_run(app, &mut run);
    }
}

/// REX-FR-AUTO: after a start, continue each run that the exit or a crash
/// stopped and that has a session it did not read.
pub(crate) fn resume_unread<R: Runtime>(app: &AppHandle<R>, queue: &GraduationQueue) {
    if waits_for_credentials(app) {
        return;
    }
    let Some(manager) = crate::compute::commands::manager(app) else {
        return;
    };
    // RNV-FR-STRT: the service of a remote environment works with nobody to press
    // Continue. Where a container of an earlier service can still work, the author
    // decides.
    let free_before =
        app.try_state::<ContinuesByItself>().and_then(|state| state.free_before.get().cloned());
    for run in &queue.runs {
        let unread = stopped_by_the_application(run)
            && (free_before.is_some()
                || manager
                    .ledger
                    .sessions_of_run(&run.project_key, &run.id)
                    .iter()
                    .any(|session| session.started));
        let freed = rests_on_a_gone_container(run, free_before.as_deref());
        if !unread && !freed {
            continue;
        }
        let own = app.try_state::<ContinuesByItself>();
        if own.is_some_and(|state| !state.begins(&run.id)) {
            continue;
        }
        let app = app.clone();
        let run_id = run.id.clone();
        crate::project_scope::context::spawn_blocking(move || {
            if freed {
                forget_block(&app, &run_id);
            }
            let continued =
                super::continue_graduation_run(app.clone(), run_id.clone(), Default::default());
            if let Some(state) = app.try_state::<ContinuesByItself>() {
                if continued.is_err() {
                    state.did_not(&run_id);
                }
            }
            crate::logging::log_info(
                &app,
                &crate::logging::BUFFER,
                &[crate::logging::Domain::Backend, crate::logging::Domain::Remote],
                "graduation continued a run with a remote session",
                crate::log_fields! { "run_id" => run_id, "continued" => continued.is_ok() },
            );
        });
    }
}

/// What names the folder of a run on a host: its stream, or the run itself
/// where it has no stream, so that the folder can end with it (REX-FR-LKAA).
fn folder_key(queue_key: &str, run_id: &str) -> String {
    match super::pr_summary::is_streamless_queue_key(queue_key) {
        true => format!("{queue_key}\u{1f}{run_id}"),
        false => queue_key.to_string(),
    }
}

/// CPV-FR-PUVF, CPV-FR-AUDK: whether the VM of the queue of `run` ends with it.
pub(super) fn vm_ends(when: DestroyWhen, run: &GraduationRun, queue: &GraduationQueue) -> bool {
    use GraduationRunState::{Completed, Discarded, Waiting};
    let open = run
        .pull_request
        .as_ref()
        .is_some_and(|held| held.state == super::record::PullRequestState::Open);
    let ended = match when {
        DestroyWhen::LimitsOnly => false,
        DestroyWhen::Merged => run.state == Discarded || (run.state == Completed && !open),
        DestroyWhen::WorkDone => run.state == Discarded || run.state.work_is_done(),
    };
    // Another run of the queue uses the VM, now or when its turn comes.
    let needed = |other: &GraduationRun| {
        other.id != run.id
            && other.queue_key() == run.queue_key()
            && !other.state.is_terminal()
            && !(when == DestroyWhen::WorkDone && other.state == Waiting)
    };
    ended && !queue.runs.iter().any(needed)
}

/// Mark the VM of a run that ended. The mark is durable, so the VM ends also
/// where the application stops now. Gives whether it marked one.
fn mark_vm_end<R: Runtime>(
    app: &AppHandle<R>,
    manager: &ComputeManager,
    providers: &[ProviderRecord],
    run: &GraduationRun,
) -> bool {
    let key = run.queue_key();
    let machines = manager.ledger.read().machines;
    let held = machines.iter().find(|m| m.project_key == run.project_key && m.stream_key == key);
    let when = held
        .and_then(|machine| providers.iter().find(|p| p.id == machine.provider_id))
        .map(|provider| provider.destroy_when);
    let (Some(when), Some(queue)) = (when, super::queue::project_queue(app)) else {
        return false;
    };
    let ends = vm_ends(when, run, &queue);
    if ends {
        manager.request_stream_end(&run.project_key, &key, EndReason::RunEnded);
    }
    crate::logging::log_info(
        app,
        &crate::logging::BUFFER,
        &[crate::logging::Domain::Backend, crate::logging::Domain::Remote],
        "compute machine at the end of a run",
        crate::log_fields! {
            "run_id" => run.id.as_str(),
            "state" => run.state.as_str(),
            "ends" => ends,
        },
    );
    ends
}

/// A run that ended reads no session, so each one stops. Its VM ends with it
/// where the provider says so.
pub(crate) fn end_run<R: Runtime>(app: &AppHandle<R>, run: &GraduationRun) {
    super::executors::run_ended(app, run);
    let Some((manager, providers)) = providers_of(app) else {
        return;
    };
    let vm_ends = mark_vm_end(app, &manager, &providers, run);
    let records = manager.ledger.sessions_of_run(&run.project_key, &run.id);
    let own = folder_key(&run.queue_key(), &run.id);
    let project_key = run.project_key.clone();
    // REX-FR-LKAA: a run with no stream has no stream that ends.
    let own = (own != run.queue_key()).then_some(own);
    if records.is_empty() && own.is_none() && !vm_ends {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        end_sessions(&manager, &providers, records).await;
        if vm_ends {
            // Now, and not at the next pass of the timer.
            manager.reap(&providers).await;
            crate::compute::commands::announce(&app);
        }
        if let Some(own) = own {
            manager.end_host_folders(&providers, &project_key, &own).await;
        }
    });
}

/// CPV-FR-DEST: the VMs of a stream end with the stream.
pub(crate) fn end_stream<R: Runtime>(app: &AppHandle<R>, project_key: &str, stream_id: &str) {
    let Some((manager, providers)) = providers_of(app) else {
        return;
    };
    let (project_key, stream_id) = (project_key.to_string(), stream_id.to_string());
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        manager.destroy_stream(&providers, &project_key, &stream_id).await;
        // No run of the stream is left to hear of lost edits.
        let _ = manager.ledger.change(|data| {
            data.sessions
                .retain(|s| !(s.lost && s.project_key == project_key && s.stream_key == stream_id));
        });
        // REX-FR-LKAA: and its folder on each host of the author.
        manager.end_host_folders(&providers, &project_key, &stream_id).await;
        super::executors::forget_queue(&manager, &project_key, &stream_id);
        crate::compute::commands::announce(&app);
    });
}

fn provider_missing() -> AgentExecutionError {
    AgentExecutionError::RemoteFailed(ComputeError::new(
        ERR_PROVIDER_MISSING,
        "The compute provider of this project is not in Settings → Machines → Compute. Choose another one.",
    ))
}

/// REX-FR-KIND: the remote launch of one dispatch, or `None` where the turn
/// runs on this machine.
pub(crate) fn launch_of<R: Runtime>(
    app: &AppHandle<R>,
    project_key: &str,
    project_root: &crate::fs::RootFs,
    request: &AgentExecutionRequest,
) -> Result<Option<Arc<RemoteLaunch>>, AgentExecutionError> {
    let (Some(exchange), Some(scope)) = (&request.exchange, &request.sandbox_scope) else {
        return Ok(None);
    };
    // EXP-FR-HERE: these turns run on this machine.
    if matches!(
        request.turn_kind,
        TurnKind::SemanticRebase | TurnKind::PrMaintenance | TurnKind::DriftCheck
    ) {
        return Ok(None);
    }
    let run_id = exchange.run_id.clone();
    let pool = load_executor_pool_from(project_root);
    // EXP-FR-KEEP: a queue with no executor runs on this machine.
    let executor = crate::compute::commands::manager(app)
        .and_then(|m| m.ledger.placement(project_key, &scope.queue_key))
        .and_then(|placement| placement.provider_id);
    let local = executor.is_none();
    // REX-FR-CJSE: a run that moved to this computer still has earlier edits
    // on a machine.
    let earlier = crate::compute::commands::manager(app)
        .is_some_and(|m| !m.ledger.sessions_of_run(project_key, &run_id).is_empty());
    if local {
        // A run that ran remotely before shows no remote state now.
        if let Some(held) = views().get_mut(&run_id) {
            *held = Held::default();
        }
        if !earlier {
            return Ok(None);
        }
    }
    let (manager, providers) = providers_of(app).ok_or_else(provider_missing)?;
    let store = app.try_state::<GlobalSettingsStore>().ok_or_else(provider_missing)?;
    let provider = match &executor {
        None => ProviderRecord::default(),
        // MSZ-FR-UGBM.
        Some(id) => crate::project_settings::machine_sizes::apply(
            project_root,
            manager.registry.get(&store, id)?,
        ),
    };
    let target = TargetKind::of(executor.is_some().then_some(&provider));
    let image_way = match pool.image_delivery {
        ImageDelivery::Ship => ImageWay::Ship,
        ImageDelivery::Build => ImageWay::Build(remote_builds(project_root)),
        ImageDelivery::Auto => ImageWay::Auto(remote_builds(project_root)),
    };
    let status = RunStatus {
        app: app.clone(),
        manager: manager.clone(),
        project_key: project_key.to_string(),
        run_id: run_id.clone(),
        part: request.turn_kind.as_str().to_string(),
        target,
        provider_label: provider.label.clone(),
    };
    Ok(Some(Arc::new(RemoteLaunch {
        manager,
        provider,
        project_key: project_key.to_string(),
        stream_key: scope.queue_key.clone(),
        folder_key: folder_key(&scope.queue_key, &run_id),
        providers,
        stay_local: local,
        stream_name: super::runs::load_run(app, &run_id)
            .map(|run| run.stream_name)
            .unwrap_or_default(),
        run_id,
        part: request.turn_kind.as_str().to_string(),
        image_way,
        local_images: Arc::new(HostImages(crate::docker::resolve_docker_backend(&store).ok())),
        side_folders: vec![
            super::driver::checks_folder::DIR.to_string(),
            super::plan_updates::scratch::DIR.to_string(),
        ],
        status: Arc::new(status),
        reconnect: Default::default(),
    })))
}
