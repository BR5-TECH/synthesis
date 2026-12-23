//! The compute provider port (CPV-FR-PORT) and the SSH target adapter
//! (CPV-FR-SSHA).

use std::collections::BTreeMap;
use std::time::Duration;

use super::{ComputeError, ERR_CANCELLED, ERR_NOT_READY};

/// CPV-FR-LABL.
pub const LABEL_MANAGED: &str = "synthesis-managed";
pub const LABEL_PROJECT: &str = "synthesis-project";
pub const LABEL_STREAM: &str = "synthesis-stream";

/// How often [`ComputeProvider::wait_ready`] asks for the status.
const POLL: Duration = Duration::from_secs(3);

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

/// CPV-FR-PORT: a source of machines. A new vendor implements this and nothing
/// else (CPV-FR-ONEP). Each call blocks, so callers use a blocking thread.
pub trait ComputeProvider: Send + Sync {
    /// The hourly price, after a check of the credential and the settings.
    fn quote(&self) -> Result<PriceQuote, ComputeError>;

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

    /// Poll until the machine runs and has an address. SSH readiness is then
    /// the connection of the one SSH path.
    fn wait_ready(
        &self,
        vendor_id: &str,
        cancelled: &dyn Fn() -> bool,
        limit: Duration,
    ) -> Result<String, ComputeError> {
        let started = std::time::Instant::now();
        loop {
            if cancelled() {
                return Err(ComputeError::new(ERR_CANCELLED, "The turn was cancelled."));
            }
            if let Some(machine) = self.status(vendor_id)? {
                if let (true, Some(address)) = (machine.running, machine.address) {
                    return Ok(address);
                }
            }
            if started.elapsed() >= limit {
                return Err(ComputeError::new(
                    ERR_NOT_READY,
                    "The VM did not become ready in time. Use Continue to try again.",
                ));
            }
            std::thread::sleep(POLL.min(limit));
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
    fn quote(&self) -> Result<PriceQuote, ComputeError> {
        Ok(PriceQuote { hourly: 0.0, currency: String::new() })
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
