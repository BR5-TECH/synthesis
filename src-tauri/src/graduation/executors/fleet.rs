//! The pool of one project as it stands now: the use and the state of each
//! executor (EXP-FR-USED, EXP-FR-ELIG, EXP-FR-LOAD).

use std::sync::Arc;

use serde::Serialize;
use tauri::{AppHandle, Manager, Runtime};

use super::{ExecutorKind, RunExecutor};
use crate::compute::manager::ComputeManager;
use crate::compute::provider::PriceQuote;
use crate::compute::registry::ProviderRecord;
use crate::compute::set_aside::AsideKind;
use crate::compute::{ComputeError, ERR_HOST_KEY_UNCONFIRMED, ERR_PROVIDER_MISSING, ERR_SPEND};
use crate::global_settings::GlobalSettingsStore;
use crate::graduation::{pr_summary::is_pr_queue_key, queue, store, GraduationState};
use crate::project::OpenProject as _;
use crate::project_scope::ProjectStores;
use crate::project_settings::executor_pool::{
    codex_login_folder, load_executor_pool_from, provider_refusal, uses_devcontainer, ExecutorPool,
};
use crate::project_settings::machine_sizes;

/// The machine that holds the project. A window of an environment is on another one.
const THIS_MACHINE: &str =
    if cfg!(feature = "desktop") { "This machine" } else { "The host itself" };

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutorState {
    Ready,
    Full,
    NoAnswer,
    Refused,
    NotEligible,
}

/// EXP-FR-LOAD: one executor as a surface reads it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecutorView {
    pub provider_id: Option<String>,
    pub label: String,
    pub kind: ExecutorKind,
    /// EXP-FR-CAPA. `None` is no limit.
    pub max_runs: Option<u32>,
    pub in_use: u32,
    pub state: ExecutorState,
    pub message: Option<String>,
    /// The code of the cause, where there is a sentence.
    pub code: Option<&'static str>,
    /// The hourly price of one VM for this project.
    pub price: Option<PriceQuote>,
}

/// One run or one VM that uses an executor.
struct Use {
    executor: Option<String>,
    project_key: String,
    queue_key: String,
}

pub(super) struct Fleet {
    pub manager: Arc<ComputeManager>,
    /// Each provider with the size that this project gives its VMs.
    pub providers: Vec<ProviderRecord>,
    pub pool: ExecutorPool,
    pub project_key: String,
    /// REX-FR-REFU: why the project uses no provider.
    refusal: Option<ComputeError>,
    uses: Vec<Use>,
}

impl Fleet {
    pub fn providers<R: Runtime>(
        app: &AppHandle<R>,
        manager: &ComputeManager,
    ) -> Vec<ProviderRecord> {
        app.try_state::<GlobalSettingsStore>()
            .and_then(|store| manager.registry.list(&store).ok())
            .unwrap_or_default()
            .into_iter()
            // CLH-FR-EHCZ: a cloud host is no executor.
            .filter(|provider| !crate::compute::registry::is_cloud_host(&provider.id))
            .collect()
    }

    /// `None` where no project is open.
    pub fn read<R: Runtime>(app: &AppHandle<R>) -> Option<Self> {
        let manager = crate::compute::commands::manager(app)?;
        let root = app.open_project_state()?.require_root().ok()?;
        let project_key = queue::project_key(app);
        let pool = load_executor_pool_from(&root);
        let refusal = pool
            .has_provider()
            .then(|| {
                provider_refusal(uses_devcontainer(&root), codex_login_folder(app, &project_key))
            })
            .flatten();
        Some(Self {
            // MSZ-FR-UGBM: a VM has the size of the project, with its own price.
            providers: Self::providers(app, &manager)
                .into_iter()
                .map(|provider| machine_sizes::apply(&root, provider))
                .collect(),
            uses: uses(app, &manager),
            manager,
            pool,
            project_key,
            refusal,
        })
    }

    fn provider(&self, id: &str) -> Option<&ProviderRecord> {
        self.providers.iter().find(|provider| provider.id == id)
    }

    /// The first executor of the pool.
    pub fn first(&self) -> Option<String> {
        self.pool.executors.first().and_then(|member| member.provider_id.clone())
    }

    fn capacity(&self, executor: Option<&str>) -> Option<u32> {
        match executor {
            None => {
                let here = self.pool.executors.iter().find(|m| m.provider_id.is_none());
                here.and_then(|member| member.max_runs).filter(|runs| *runs > 0)
            }
            Some(id) => {
                let provider = self.provider(id)?;
                match provider.kind.provisions() {
                    true => Some(provider.max_machines),
                    false => provider.max_runs,
                }
            }
        }
    }

    /// EXP-FR-USED. A queue does not count against itself.
    fn in_use(&self, executor: Option<&str>, except: Option<&str>) -> u32 {
        let count = self.uses.iter().filter(|used| {
            let own = used.project_key == self.project_key;
            used.executor.as_deref() == executor
                && (own || executor.is_some())
                && !(own && except == Some(used.queue_key.as_str()))
        });
        u32::try_from(count.count()).unwrap_or(u32::MAX)
    }

    /// EXP-FR-ELIG: why no run of the project goes to the provider.
    fn not_eligible(&self, id: &str) -> Option<(&'static str, String)> {
        let Some(provider) = self.provider(id) else {
            return Some((
                ERR_PROVIDER_MISSING,
                "This executor is not in Global settings.".to_string(),
            ));
        };
        if let Some(refusal) = &self.refusal {
            return Some((refusal.code, refusal.message.clone()));
        }
        let unconfirmed = match provider.kind.provisions() {
            true if provider.sized_by_project => provider.confirmed_price.is_none().then_some(
                "The price of the VM size of this project is not confirmed. Confirm it in Project settings, in the Execution section.",
            ),
            true => provider.confirmed_price.is_none().then_some(
                "The spend is not confirmed. Confirm it in Global settings, in the Compute section.",
            ),
            false => provider.host_fingerprint.is_none().then_some(
                "The host key is not confirmed. Confirm it in Global settings, in the Compute section.",
            ),
        };
        let code = if provider.kind.provisions() { ERR_SPEND } else { ERR_HOST_KEY_UNCONFIRMED };
        unconfirmed.map(|sentence| (code, sentence.to_string()))
    }

    /// The state of an executor for a run of `queue_key`, with the code and the
    /// sentence of its cause.
    pub fn state(
        &self,
        executor: Option<&str>,
        queue_key: Option<&str>,
    ) -> (ExecutorState, Option<(&'static str, String)>) {
        if let Some(id) = executor {
            if let Some(reason) = self.not_eligible(id) {
                return (ExecutorState::NotEligible, Some(reason));
            }
            if let Some(aside) = self.manager.aside.of(id, &self.project_key) {
                let state = match aside.kind {
                    AsideKind::NoAnswer => ExecutorState::NoAnswer,
                    AsideKind::Refused => ExecutorState::Refused,
                };
                return (state, Some((aside.code, aside.message)));
            }
        }
        let full =
            self.capacity(executor).is_some_and(|max| self.in_use(executor, queue_key) >= max);
        (if full { ExecutorState::Full } else { ExecutorState::Ready }, None)
    }

    /// EXP-FR-PLAC, EXP-FR-PREF: the executor of a new run. The outer `None` is
    /// no executor. The inner one is this machine.
    pub fn choose(
        &self,
        queue_key: &str,
        preferred: Option<Option<&str>>,
    ) -> Option<Option<String>> {
        let ready = |executor: Option<&str>| {
            self.pool.holds(executor)
                && self.state(executor, Some(queue_key)).0 == ExecutorState::Ready
        };
        if let Some(executor) = preferred.filter(|executor| ready(*executor)) {
            return Some(executor.map(str::to_string));
        }
        let mut members = self.pool.executors.iter().map(|member| &member.provider_id);
        members.find(|id| ready(id.as_deref())).cloned()
    }

    pub fn shown(&self, executor: Option<&str>) -> RunExecutor {
        let provider = executor.and_then(|id| self.provider(id));
        RunExecutor {
            id: executor.map(str::to_string),
            label: match (executor, provider) {
                (None, _) => THIS_MACHINE.to_string(),
                (Some(_), Some(provider)) => provider.label.clone(),
                (Some(id), None) => id.to_string(),
            },
            kind: match provider.map(|provider| provider.kind.provisions()) {
                _ if executor.is_none() => ExecutorKind::ThisMachine,
                Some(true) => ExecutorKind::VmProvider,
                _ => ExecutorKind::SshHost,
            },
        }
    }

    pub fn views(&self) -> Vec<ExecutorView> {
        let members = self.pool.executors.iter().map(|member| member.provider_id.as_deref());
        members
            .map(|executor| {
                let (state, cause) = self.state(executor, None);
                let (code, message) = cause.unzip();
                let provider = executor.and_then(|id| self.provider(id));
                let RunExecutor { id, label, kind } = self.shown(executor);
                ExecutorView {
                    provider_id: id,
                    label,
                    kind,
                    max_runs: self.capacity(executor),
                    in_use: self.in_use(executor, None),
                    state,
                    message,
                    code,
                    price: provider.and_then(|provider| provider.confirmed_price.clone()),
                }
            })
            .collect()
    }
}

/// EXP-FR-USED: the runs of every open project that hold a project slot, and
/// each VM that no such run uses.
fn uses<R: Runtime>(app: &AppHandle<R>, manager: &ComputeManager) -> Vec<Use> {
    let ledger = manager.ledger.read();
    let mut uses: Vec<Use> = Vec::new();
    crate::project_scope::for_each_project(app, || {
        let project_key = queue::project_key(app);
        if project_key.is_empty() {
            return;
        }
        let mut queues: Vec<String> = Vec::new();
        if let (Ok(fs), Ok(base)) = (store::store_fs(app), store::store_base(app)) {
            let index = store::read_queue_index(&fs, &base, &project_key);
            queues.extend(index.runs.iter().filter(|e| e.holds_slot()).map(|e| e.queue_key()));
        }
        if let Some(state) = app.try_project_store::<GraduationState>() {
            queues.extend(state.claimed_queues());
        }
        queues.retain(|key| !is_pr_queue_key(key));
        queues.sort();
        queues.dedup();
        uses.extend(queues.into_iter().map(|queue_key| {
            let placement = ledger
                .placements
                .iter()
                .find(|p| p.project_key == project_key && p.queue_key == queue_key);
            Use {
                executor: placement.and_then(|p| p.provider_id.clone()),
                project_key: project_key.clone(),
                queue_key,
            }
        }));
    });
    for machine in &ledger.machines {
        let counted = uses.iter().any(|used| {
            used.executor.as_ref() == Some(&machine.provider_id)
                && used.project_key == machine.project_key
                && used.queue_key == machine.stream_key
        });
        if !counted {
            uses.push(Use {
                executor: Some(machine.provider_id.clone()),
                project_key: machine.project_key.clone(),
                queue_key: machine.stream_key.clone(),
            });
        }
    }
    uses
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compute::ledger::Ledger;
    use crate::compute::manager::SshConnector;
    use crate::compute::provider::PriceQuote;
    use crate::compute::registry::{ProviderKind, Registry};
    use crate::compute::tests::MemorySecrets;
    use crate::project_settings::executor_pool::PoolMember;

    const OWN: &str = "/own";
    const OTHER: &str = "/other";

    fn fleet(uses: &[(Option<&str>, &str, &str)]) -> Fleet {
        let secrets = Arc::new(MemorySecrets::default());
        let registry = Registry::new(secrets.clone());
        let ledger = Arc::new(Ledger::in_memory());
        let price = PriceQuote { hourly: 0.01, currency: "EUR".to_string() };
        let used = |(executor, project, queue): &(Option<&str>, &str, &str)| Use {
            executor: executor.map(str::to_string),
            project_key: project.to_string(),
            queue_key: queue.to_string(),
        };
        Fleet {
            manager: Arc::new(ComputeManager::new(
                ledger,
                registry,
                secrets,
                Arc::new(SshConnector),
            )),
            providers: vec![
                ProviderRecord {
                    id: "box".to_string(),
                    host_fingerprint: Some("SHA256:box".to_string()),
                    max_runs: Some(2),
                    ..Default::default()
                },
                ProviderRecord {
                    id: "vms".to_string(),
                    kind: ProviderKind::Hetzner,
                    confirmed_price: Some(price),
                    max_machines: 1,
                    ..Default::default()
                },
                ProviderRecord { id: "new".to_string(), ..Default::default() },
            ],
            pool: ExecutorPool {
                executors: vec![
                    PoolMember::provider("new"),
                    PoolMember::provider("box"),
                    PoolMember::provider("vms"),
                    PoolMember { provider_id: None, max_runs: Some(1) },
                ],
                ..Default::default()
            },
            project_key: OWN.to_string(),
            refusal: None,
            uses: uses.iter().map(used).collect(),
        }
    }

    // EXP-FR-PLAC, EXP-FR-PREF, EXP-FR-ELIG, EXP-FR-USED, EXP-FR-CAPA: the
    // executor of a new run of the queue "q".
    #[test]
    fn a_run_gets_the_first_executor_that_can_take_it() {
        let two = [(Some("box"), OWN, "a"), (Some("box"), OTHER, "b")];
        let more = |last| [two[0], two[1], (Some("vms"), OTHER, "c"), last];
        for (uses, preferred, expected) in [
            // `new` has no confirmed host key.
            (&[][..], None, Some("box")),
            (&[(Some("box"), OTHER, "b")], None, Some("box")),
            // The runs of every project count against a host.
            (&two, None, Some("vms")),
            (&more((None, OTHER, "d")), None, Some("here")),
            (&more((None, OWN, "d")), None, None),
            (&[], Some(Some("vms")), Some("vms")),
            (&[], Some(None), Some("here")),
            (&two, Some(Some("box")), Some("vms")),
            // The queue does not count against itself.
            (&[two[0], (Some("box"), OWN, "q")], Some(Some("box")), Some("box")),
            // An executor that left the pool is not preferred.
            (&[], Some(Some("gone")), Some("box")),
        ] {
            let chosen = fleet(uses).choose("q", preferred);
            let chosen = chosen.map(|id| id.unwrap_or("here".to_string()));
            assert_eq!(chosen.as_deref(), expected, "{uses:?} {preferred:?}");
        }
    }

    // EXP-FR-ELIG, REX-FR-REFU: a project that cannot leave this machine uses
    // this machine alone.
    #[test]
    fn a_project_that_cannot_leave_stays_here() {
        let mut fleet = fleet(&[]);
        fleet.refusal = provider_refusal(true, false);
        assert_eq!(fleet.choose("q", Some(Some("box"))), Some(None));
        assert_eq!(fleet.state(Some("box"), None).0, ExecutorState::NotEligible);
    }

    // EXP-FR-ELIG, EXP-FR-CAPA, CPV-FR-SPND: no VM starts with no confirmed
    // spend, and an executor with no number has no limit.
    #[test]
    fn an_unconfirmed_spend_starts_no_vm_and_no_number_is_no_limit() {
        let own: Vec<String> = (0..20).map(|n| format!("s{n}")).collect();
        let uses: Vec<_> = own.iter().map(|queue| (None, OWN, queue.as_str())).collect();
        let mut fleet = fleet(&uses);
        fleet.providers[1].confirmed_price = None;
        fleet.pool.executors = vec![PoolMember::provider("vms"), PoolMember::default()];
        assert_eq!(fleet.choose("q", None), Some(None));
        assert_eq!(fleet.state(Some("vms"), None).0, ExecutorState::NotEligible);
        // MSZ-FR-EMUD: the size of a project has a price of its own.
        fleet.providers[1].sized_by_project = true;
        let (state, reason) = fleet.state(Some("vms"), None);
        assert_eq!(state, ExecutorState::NotEligible);
        assert!(reason.is_some_and(|(code, reason)| {
            code == ERR_SPEND && reason.contains("Execution section")
        }));
    }
}
