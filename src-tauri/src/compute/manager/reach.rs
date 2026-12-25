//! The way to a VM that starts: its address, its first connection, and its own
//! host key (CPV-FR-PORT, CPV-FR-ROTA). A VM of a run and a cloud host share it.

use std::sync::Arc;
use std::time::Duration;

use super::{blocking, log_failed, ComputeManager, STEP_LIMIT};
use crate::compute::cloud_init::ROTATE_HOST_KEY;
use crate::compute::provider::{ComputeProvider, Purpose};
use crate::compute::shell::{self, Input, Shell};
use crate::compute::ssh::SshTarget;
use crate::compute::{keys, ComputeError, ERR_NOT_READY};

impl ComputeManager {
    /// CPV-FR-PORT: let this computer through the firewall of the vendor.
    pub(in crate::compute) async fn allow_access(
        &self,
        purpose: Purpose,
        adapter: Arc<dyn ComputeProvider>,
    ) -> Result<bool, ComputeError> {
        let owner = self.ledger.owner.clone();
        blocking(move || adapter.allow_access(purpose, &owner)).await
    }

    /// Wait until the vendor says that the VM runs, or until a cancel.
    pub(in crate::compute) async fn wait_ready(
        &self,
        cancelled: &(dyn Fn() -> bool + Sync),
        adapter: Arc<dyn ComputeProvider>,
        vendor_id: String,
    ) -> Result<String, ComputeError> {
        let limit = self.timing.ready_limit;
        // The blocking wait sees a cancel through this flag.
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let seen = stop.clone();
        let wait = blocking(move || {
            let stopped = || seen.load(std::sync::atomic::Ordering::SeqCst);
            adapter.wait_ready(&vendor_id, &stopped, limit)
        });
        tokio::pin!(wait);
        loop {
            tokio::select! {
                answer = &mut wait => return answer,
                _ = tokio::time::sleep(Duration::from_millis(100)) => {
                    if cancelled() {
                        stop.store(true, std::sync::atomic::Ordering::SeqCst);
                    }
                }
            }
        }
    }

    /// The SSH server of a new VM answers some time after the VM runs.
    pub(in crate::compute) async fn first_connection(
        &self,
        cancelled: &(dyn Fn() -> bool + Sync),
        machine_id: &str,
        target: &SshTarget,
    ) -> Result<Shell, ComputeError> {
        let started = tokio::time::Instant::now();
        loop {
            if cancelled() {
                return Err(super::cancelled());
            }
            let tried =
                tokio::time::timeout(self.timing.connect_try, self.connector.connect(target))
                    .await
                    .unwrap_or_else(|_| {
                        Err(ComputeError::new(ERR_NOT_READY, "The VM did not answer SSH yet."))
                    });
            match tried {
                Ok(shell) => return Ok(shell),
                Err(error) if started.elapsed() >= self.timing.ssh_limit => {
                    log_failed("compute first connection failed", machine_id, &error);
                    return Err(ComputeError::new(
                        ERR_NOT_READY,
                        "The VM did not answer SSH in time. Use Continue to try again.",
                    ));
                }
                Err(_) => tokio::time::sleep(self.timing.connect_pause).await,
            }
        }
    }

    /// CPV-FR-ROTA: replace the injected host key over a connection, and give the
    /// fingerprint of the new one.
    pub(in crate::compute) async fn rotate_host_key(shell: &Shell) -> Result<String, ComputeError> {
        let rotate = shell::check(shell.as_ref(), ROTATE_HOST_KEY, Input::None, "host key");
        let rotated = tokio::time::timeout(STEP_LIMIT, rotate)
            .await
            .map_err(|_| ComputeError::new(ERR_NOT_READY, "The VM did not answer in time."))??;
        keys::fingerprint_of_line(&rotated.text())
    }
}
