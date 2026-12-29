//! The collaborators of the module, as Tauri-managed state.

use super::*;

/// AAP-FR-VRPI: for each provider, how many times a verification or a Clear of
/// this process wrote its configuration. The refresh at start compares it.
pub(super) type Revisions = std::collections::HashMap<String, u64>;

/// The module's collaborators, as Tauri-managed state. The registry itself is
/// not here — it lives in the user-global store (GSS-FR-27), which
/// `GlobalSettingsStore` owns.
pub struct AiApiIntegrations {
    pub(super) prober: Box<dyn EndpointProber>,
    /// AAP-FR-QRAX: how a Custom verification asks a host for each model's
    /// detected values. `NoDetection` unless set, so a test sends no request.
    pub(super) detector: Box<dyn detection::ModelDetector>,
    /// AAP-FR-23: `openrouter` alone is reached through its SDK, because it is
    /// the only provider whose listing reports per-model reasoning. `None`
    /// routes it through `prober` like any other, which is what tests do.
    openrouter_prober: Option<Box<dyn EndpointProber>>,
    pub(super) secrets: Box<dyn SecretStore>,
    /// Serialises read-modify-write cycles over the registry, so two concurrent
    /// `invoke`s cannot interleave and silently discard one another's record.
    /// It guards the revisions too (AAP-FR-VRPI).
    pub(super) write_lock: Mutex<Revisions>,
}

impl Default for AiApiIntegrations {
    fn default() -> Self {
        Self::new(
            Box::new(HttpEndpointProber),
            Box::new(crate::secret_vault::VaultSecrets::new(
                crate::secret_vault::global(),
                VAULT_NAMESPACE,
            )),
        )
        .with_openrouter_prober(Box::new(OpenRouterProber))
        .with_detector(Box::new(detection::HttpModelDetector::new()))
    }
}

impl AiApiIntegrations {
    pub fn new(prober: Box<dyn EndpointProber>, secrets: Box<dyn SecretStore>) -> Self {
        Self {
            prober,
            detector: Box::new(detection::NoDetection),
            openrouter_prober: None,
            secrets,
            write_lock: Mutex::default(),
        }
    }

    pub fn with_detector(mut self, detector: Box<dyn detection::ModelDetector>) -> Self {
        self.detector = detector;
        self
    }

    pub fn with_openrouter_prober(mut self, prober: Box<dyn EndpointProber>) -> Self {
        self.openrouter_prober = Some(prober);
        self
    }

    /// AAP-FR-VRPI: the registry lock for a writer of another module that
    /// replaces the records and keys of `records`. It raises their revisions,
    /// so a refresh that runs for them discards its result.
    pub(crate) fn lock_for_replace(
        &self,
        records: &[AiApiRecord],
    ) -> Result<std::sync::MutexGuard<'_, Revisions>, String> {
        let mut revisions =
            self.write_lock.lock().map_err(|e| format!("ai api registry poisoned: {e}"))?;
        for record in records {
            *revisions.entry(record.provider.clone()).or_default() += 1;
        }
        Ok(revisions)
    }

    /// AAP-FR-23: which client reaches this provider. The dependency's blast
    /// radius is exactly this match — every other provider keeps the generic
    /// path, so an SDK that breaks cannot cost the application the other three.
    pub(super) fn prober_for(&self, provider: &str) -> &dyn EndpointProber {
        match (provider, self.openrouter_prober.as_ref()) {
            ("openrouter", Some(prober)) => &**prober,
            _ => &*self.prober,
        }
    }
}
