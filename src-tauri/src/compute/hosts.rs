//! Cloud hosts: the permanent VMs that hold a remote environment
//! (`specifications/core/CLH-cloud-hosts.md`). No rule that ends the VM of a run
//! reads a record of this module (CLH-FR-ICXF, CLH-FR-XNHI).

pub mod create;
pub mod life;
pub mod need;
pub mod offers;
pub mod setup;
pub mod store;
pub mod strays;

use serde::{Deserialize, Serialize};

pub use self::need::{suggest, FirstNeed, Need};
pub use self::offers::{Offer, ProviderOffers};
pub use self::store::{HostRecord, Hosts};
use super::provider::Power;
use super::registry::{PoweredOff, ProviderKind};
use super::ComputeError;

/// The state of a cloud host as a surface shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HostState {
    Creating,
    /// CLH-FR-BUPP: the application ended during the creation.
    Incomplete,
    Running,
    Starting,
    Stopping,
    Stopped,
    Resizing,
    Deleting,
    /// CLH-FR-PFCG.
    Gone,
    Unknown,
}

impl From<Power> for HostState {
    fn from(power: Power) -> Self {
        match power {
            Power::Starting => Self::Starting,
            Power::Running => Self::Running,
            Power::Stopping => Self::Stopping,
            Power::Stopped => Self::Stopped,
        }
    }
}

/// The step of a creation that is in progress.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// The vendor makes the VM.
    CreateVm,
    /// Docker, the user of the service, and the updates.
    SetUp,
    /// The service of the environment comes to the VM.
    InstallService,
}

/// Why an operation on a host did not succeed.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostFailure {
    pub code: String,
    pub message: String,
}

impl From<&ComputeError> for HostFailure {
    fn from(error: &ComputeError) -> Self {
        Self { code: error.code.to_string(), message: error.message.clone() }
    }
}

/// A cloud host as a surface reads it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudHost {
    pub id: String,
    pub name: String,
    pub provider_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub environment: Option<String>,
    pub state: HostState,
    pub offer: Offer,
    pub idle_stop: bool,
    /// When the laptop saw for the first time that the VM is stopped, in Unix
    /// milliseconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stopped_at: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phase: Option<Phase>,
    /// What the step does now, as a sentence.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// CLH-FR-AHML: why the last delete did not succeed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure: Option<HostFailure>,
    /// CLH-FR-RXVQ: the vendor holds the VM, and the application has no record.
    pub unrecorded: bool,
}

/// CLH-FR-NVHE: whether a VM of this kind costs less while it is stopped.
pub fn stops_when_idle(kind: ProviderKind) -> bool {
    kind.billing().is_some_and(|billing| billing.powered_off == PoweredOff::DiskOnly)
}
