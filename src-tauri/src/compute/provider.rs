//! The compute provider port (CPV-FR-PORT) and the SSH target adapter
//! (CPV-FR-SSHA).

use std::collections::BTreeMap;
use std::time::Duration;

use super::{ComputeError, ERR_CANCELLED, ERR_NOT_READY, ERR_PROVISIONING_FAILED};

/// CPV-FR-LABL.
pub const LABEL_MANAGED: &str = "synthesis-managed";
pub const LABEL_PROJECT: &str = "synthesis-project";
pub const LABEL_STREAM: &str = "synthesis-stream";
/// The installation that made the VM.
pub const LABEL_OWNER: &str = "synthesis-owner";
/// The end of the maximum lifetime, in Unix seconds.
pub const LABEL_ENDS: &str = "synthesis-ends";

/// How often [`ComputeProvider::wait_ready`] asks for the status.
const POLL: Duration = Duration::from_secs(2);

/// What a provider is asked to create. It holds no secret: `user_data` holds
/// only the injected bootstrap host key (CPV-FR-BOOT).
pub struct MachineRequest {
    /// Unique, and written to the ledger before the create call (CPV-FR-RECD).
    pub name: String,
    pub labels: BTreeMap<String, String>,
    pub user_data: String,
    pub public_key: String,
}

/// One machine as the vendor holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct VendorMachine {
    pub vendor_id: String,
    pub name: String,
    pub address: Option<String>,
    pub running: bool,
    pub labels: BTreeMap<String, String>,
    pub created_at: Option<String>,
}

/// The hourly price of one machine.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PriceQuote {
    pub hourly: f64,
    pub currency: String,
}

/// CPV-FR-THTZ, MSZ-FR-JMUR: what the check of the settings of a provider, or
/// of a size, gives.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Quote {
    pub price: PriceQuote,
    /// The architecture as Docker names it: `amd64` or `arm64`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub architecture: Option<String>,
    /// MSZ-FR-GRME: the vendor can bill more than the price.
    #[serde(default)]
    pub extra_cost: bool,
}

/// MSZ-FR-YDYV: how a VM gets its processors.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CpuKind {
    Shared,
    Dedicated,
    Burstable,
}

/// CPV-FR-SYAH: one type of machine that the vendor offers.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerType {
    pub name: String,
    pub architecture: String,
    pub cores: u64,
    pub memory_gb: f64,
    /// The disk that the type includes, where the vendor states it.
    pub disk_gb: Option<u64>,
    /// `None` where the vendor does not state it.
    pub cpu: Option<CpuKind>,
    /// MSZ-FR-GRME.
    pub extra_cost: bool,
    pub currency: String,
    pub locations: Vec<ServerTypeLocation>,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerTypeLocation {
    pub name: String,
    /// MSZ-FR-LQPV: without a disk that the author sets.
    pub hourly: f64,
    /// Whether a new machine can have this type here.
    pub offered: bool,
}

/// CPV-FR-PORT: a source of machines. A new vendor implements this and nothing
/// else (CPV-FR-ONEP). Each call blocks, so callers use a blocking thread.
pub trait ComputeProvider: Send + Sync {
    /// The price and the architecture, after a check of the credential and the
    /// settings.
    fn quote(&self) -> Result<Quote, ComputeError>;

    /// CPV-FR-SYAH. Empty where the kind has no types.
    fn server_types(&self) -> Result<Vec<ServerType>, ComputeError> {
        Ok(Vec::new())
    }

    /// CPV-FR-ZSIQ: remove the access keys of the installation `owner` at the
    /// vendor, except those whose name `in_use` accepts. It asks after it read
    /// the keys, so a key that a provisioning makes now stays.
    fn remove_left_keys(
        &self,
        _owner: &str,
        _in_use: &dyn Fn(&str) -> bool,
    ) -> Result<(), ComputeError> {
        Ok(())
    }

    /// CPV-FR-PORT: let this computer through the firewall that the vendor holds
    /// for the machines of the installation `owner`. Gives whether a rule
    /// changed.
    fn allow_access(&self, _owner: &str) -> Result<bool, ComputeError> {
        Ok(false)
    }

    /// Create the machine, or answer the machine of this name (CPV-FR-IDEM).
    fn provision(&self, request: &MachineRequest) -> Result<VendorMachine, ComputeError>;

    /// `None` where the vendor holds no such machine.
    fn status(&self, vendor_id: &str) -> Result<Option<VendorMachine>, ComputeError>;

    /// The machine of this name, for a record whose create call has no answer.
    fn find(&self, name: &str) -> Result<Option<VendorMachine>, ComputeError>;

    /// Power a stopped machine on again.
    fn start(&self, vendor_id: &str) -> Result<(), ComputeError>;

    /// A machine that is gone already is a success.
    fn destroy(&self, vendor_id: &str) -> Result<(), ComputeError>;

    /// Every machine that carries the application's label (CPV-FR-ORPH).
    fn list(&self) -> Result<Vec<VendorMachine>, ComputeError>;

    /// The pause between two reads of [`ComputeProvider::wait_ready`].
    fn poll(&self) -> Duration {
        POLL
    }

    /// Poll until the machine runs and has an address. SSH readiness is then
    /// the connection of the one SSH path.
    fn wait_ready(
        &self,
        vendor_id: &str,
        cancelled: &dyn Fn() -> bool,
        limit: Duration,
    ) -> Result<String, ComputeError> {
        let started = std::time::Instant::now();
        let mut seen = false;
        loop {
            if cancelled() {
                return Err(ComputeError::new(ERR_CANCELLED, "The turn was cancelled."));
            }
            match self.status(vendor_id)? {
                Some(machine) => {
                    if let (true, Some(address)) = (machine.running, machine.address) {
                        return Ok(address);
                    }
                    seen = true;
                }
                None if seen => {
                    return Err(ComputeError::new(
                        ERR_PROVISIONING_FAILED,
                        "The vendor ended the VM while it started. Use Continue to try again.",
                    ))
                }
                None => {}
            }
            if started.elapsed() >= limit {
                return Err(ComputeError::new(
                    ERR_NOT_READY,
                    "The VM did not become ready in time. Use Continue to try again.",
                ));
            }
            std::thread::sleep(self.poll().min(limit));
        }
    }
}

/// CPV-FR-SSHA: a host the author already has.
pub struct SshHost {
    pub host: String,
}

impl SshHost {
    fn machine(&self, name: &str) -> VendorMachine {
        VendorMachine {
            vendor_id: name.to_string(),
            name: name.to_string(),
            address: Some(self.host.clone()),
            running: true,
            labels: BTreeMap::new(),
            created_at: None,
        }
    }
}

impl ComputeProvider for SshHost {
    fn quote(&self) -> Result<Quote, ComputeError> {
        let price = PriceQuote { hourly: 0.0, currency: String::new() };
        Ok(Quote { price, architecture: None, extra_cost: false })
    }

    fn provision(&self, request: &MachineRequest) -> Result<VendorMachine, ComputeError> {
        Ok(self.machine(&request.name))
    }

    fn status(&self, vendor_id: &str) -> Result<Option<VendorMachine>, ComputeError> {
        Ok(Some(self.machine(vendor_id)))
    }

    fn find(&self, _name: &str) -> Result<Option<VendorMachine>, ComputeError> {
        Ok(None)
    }

    fn start(&self, _vendor_id: &str) -> Result<(), ComputeError> {
        Ok(())
    }

    fn destroy(&self, _vendor_id: &str) -> Result<(), ComputeError> {
        Ok(())
    }

    fn list(&self) -> Result<Vec<VendorMachine>, ComputeError> {
        Ok(Vec::new())
    }
}
