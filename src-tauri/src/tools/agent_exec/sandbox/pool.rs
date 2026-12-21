//! EAC-FR-DWBS / EAC-FR-UEFI: the methods of the one-VM-per-scope pool.
//!
//! Split out of `sandbox.rs` for size alone. The pool's fields and its reuse
//! rule stay there.

use super::*;

impl SandboxPool {
    pub fn new(runtime: Arc<dyn SandboxRuntime>) -> SandboxPool {
        SandboxPool {
            runtime,
            slots: Mutex::new(HashMap::new()),
            epoch: std::sync::atomic::AtomicU64::new(0),
            project_epochs: Mutex::new(HashMap::new()),
            boot_bound: BOOT_BOUND,
            stdio_kill_grace: STDIO_KILL_GRACE,
        }
    }

    /// A pool whose boots have a bound other than [`BOOT_BOUND`], for a test.
    #[cfg(test)]
    pub fn with_boot_bound(mut self, bound: Duration) -> SandboxPool {
        self.boot_bound = bound;
        self
    }

    pub(super) fn slot(&self, vm: &str) -> Slot {
        let mut slots = self.slots.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        slots.entry(vm.to_string()).or_default().clone()
    }

    /// EAC-FR-UEFI / EAC-FR-ZIYG: make sure the scope's VM runs with `spec`,
    /// and run one process in it.
    pub async fn launch<S>(
        &self,
        sink: &S,
        launch: SandboxLaunch<'_>,
        process: SandboxProcess<'_>,
    ) -> Result<RuntimeOutcome, SandboxLaunchError>
    where
        S: LogSink + Clone + Send + Sync + 'static,
    {
        let cancel = process.cancel.clone();
        match self.ensure(sink, &launch, &cancel).await? {
            Some(held) => self.run_held(sink, held, process).await,
            None => Ok(cancelled_outcome()),
        }
    }

    /// EAC-FR-DWBS / EAC-FR-UEFI: the ensure step of a launch. It takes the
    /// scope's slot, and reuses or boots the VM. The returned [`HeldVm`] keeps
    /// the slot until it is dropped, so no other launch of the scope runs in
    /// the VM while the holder uses it. `Ok(None)` where the run was cancelled
    /// (EAC-FR-MIQG).
    pub async fn ensure<S>(
        &self,
        sink: &S,
        launch: &SandboxLaunch<'_>,
        cancel: &CancellationToken,
    ) -> Result<Option<HeldVm>, SandboxLaunchError>
    where
        S: LogSink + Clone + Send + Sync + 'static,
    {
        if let Some(reason) = launch.settings.unsupported_reason {
            return Err(self.failed(
                sink,
                launch.vm,
                &launch.spec.image,
                SandboxFailureCause::UnsupportedHost,
                reason.as_str().to_string(),
            ));
        }
        // EAC-FR-MIQG: the wait for the scope's VM ends when the run is
        // cancelled. A launch that holds the slot ends on its own cancellation.
        let slot = self.slot(launch.vm);
        let mut booted = tokio::select! {
            biased;
            () = until_cancelled(cancel) => {
                logging::log_info(
                    sink,
                    &BUFFER,
                    &DOMAINS,
                    "sandbox launch cancelled while it waited for the VM",
                    log_fields! { "vm" => launch.vm },
                );
                return Ok(None);
            }
            booted = slot.lock_owned() => booted,
        };
        let epoch = self.epoch_of(launch.vm);
        let identities = source_identities(launch.spec);
        let mut decision = reuse(booted.as_ref(), launch, &identities, epoch);
        if matches!(decision, Reuse::Yes) {
            // EAC-FR-JRVY: a reused VM sees what the host changed since the
            // previous launch, or it is rebooted.
            if let Err(message) = self.runtime.refresh(launch.vm).await {
                logging::log_warn(
                    sink,
                    &BUFFER,
                    &DOMAINS,
                    "sandbox VM caches could not be dropped",
                    log_fields! { "vm" => launch.vm, "message" => message.as_str() },
                );
                decision = Reuse::No("refresh_failed");
            }
        }
        if matches!(decision, Reuse::Yes) {
            // EAC-FR-XDTN: a reused VM whose pin cannot be written is rebooted.
            if let Some(slot) = booted.as_mut() {
                if let Err(message) = self.pin(launch.vm, launch, slot).await {
                    logging::log_warn(
                        sink,
                        &BUFFER,
                        &DOMAINS,
                        "sandbox gateway pin could not be written",
                        log_fields! { "vm" => launch.vm, "message" => message.as_str() },
                    );
                    decision = Reuse::No("pin_failed");
                }
            }
        }
        // EAC-FR-QMRW: a reused VM keeps its daemon; one whose daemon no longer
        // answers and cannot start again is rebooted.
        if matches!(decision, Reuse::Yes)
            && launch.spec.docker_daemon
            && !self.reused_daemon_answers(sink, launch).await
        {
            decision = Reuse::No("daemon_failed");
        }
        match decision {
            Reuse::Yes => {
                logging::log_info(
                    sink,
                    &BUFFER,
                    &DOMAINS,
                    "sandbox VM reused",
                    log_fields! { "vm" => launch.vm, "image" => launch.spec.image.as_str() },
                );
            }
            decision => {
                if let Reuse::No(reason) = decision {
                    logging::log_info(
                        sink,
                        &BUFFER,
                        &DOMAINS,
                        "sandbox VM rebooted for a changed launch",
                        log_fields! {
                            "vm" => launch.vm,
                            "image" => launch.spec.image.as_str(),
                            "reason" => reason,
                            "turn_kind" => launch.turn_kind.as_str(),
                        },
                    );
                    self.runtime.stop(launch.vm).await;
                }
                *booted = None;
                self.bounded_boot(sink, launch, cancel).await?;
                if cancel.is_cancelled() {
                    // EAC-FR-MIQG: the boot ended as the run was cancelled.
                    // The VM is not recorded as booted, so it is stopped and
                    // the next launch boots a new one.
                    logging::log_info(
                        sink,
                        &BUFFER,
                        &DOMAINS,
                        "sandbox VM stopped, because the run was cancelled as it booted",
                        log_fields! { "vm" => launch.vm, "image" => launch.spec.image.as_str() },
                    );
                    self.runtime.stop(launch.vm).await;
                    return Ok(None);
                }
                let mut fresh = Booted { spec: launch.spec.clone(), identities, epoch, pins: None };
                // EAC-FR-XDTN: a VM that this launch booted and cannot pin is
                // stopped, and the launch fails.
                if let Err(message) = self.pin(launch.vm, launch, &mut fresh).await {
                    self.runtime.stop(launch.vm).await;
                    return Err(self.failed(
                        sink,
                        launch.vm,
                        &launch.spec.image,
                        SandboxFailureCause::BootFailed,
                        format!("the gateway pin could not be written: {message}"),
                    ));
                }
                // EAC-FR-QMRW / EAC-FR-ZPTA: a VM whose daemon is not available
                // is stopped and kept for no later launch.
                if launch.spec.docker_daemon
                    && self.start_docker_daemon(sink, launch, cancel).await?.is_some()
                {
                    return Ok(None);
                }
                *booted = Some(fresh);
            }
        }
        Ok(Some(HeldVm {
            vm: launch.vm.to_string(),
            booted,
            runtime: self.runtime.clone(),
            stdio_kill_grace: self.stdio_kill_grace,
        }))
    }

    /// EAC-FR-ZIYG: the run step of a launch: one process in the VM that
    /// `held` holds. The slot is given back when the process ends.
    pub async fn run_held<S>(
        &self,
        sink: &S,
        held: HeldVm,
        process: SandboxProcess<'_>,
    ) -> Result<RuntimeOutcome, SandboxLaunchError>
    where
        S: LogSink + Clone + Send + Sync + 'static,
    {
        let HeldVm { vm, mut booted, .. } = held;
        let launch_vm = vm.as_str();
        let mut outcome = self.runtime.run(launch_vm, process).await;
        // EAC-FR-KWXB: a killed process whose end the VM did not report can
        // still write in the mounted working copy, so its VM is stopped. The
        // next launch of the scope boots a new one.
        if let Some(ran) = outcome.as_mut().ok().filter(|ran| ran.stop_unconfirmed) {
            logging::log_warn(
                sink,
                &BUFFER,
                &DOMAINS,
                "sandbox process did not report its end after the kill, so its VM is stopped",
                log_fields! { "vm" => launch_vm },
            );
            *booted = None;
            self.runtime.stop(launch_vm).await;
            ran.stop_unconfirmed = false;
        }
        if matches!(outcome, Err(RuntimeError::LaunchFailed(_) | RuntimeError::Unavailable)) {
            // The process could not start in the VM, so the VM is not trusted
            // again: the next launch of this scope boots a new one.
            logging::log_warn(
                sink,
                &BUFFER,
                &DOMAINS,
                "sandbox VM could not start the process and will be rebooted",
                log_fields! { "vm" => launch_vm },
            );
            *booted = None;
            self.runtime.stop(launch_vm).await;
        }
        drop(booted);
        outcome.map_err(SandboxLaunchError::Runtime)
    }

    /// EAC-FR-MIQG / EAC-FR-MNEH: [`Self::boot`], abandoned when the run is
    /// cancelled or when it does not end within the boot bound. An abandoned
    /// boot stops what it left of the VM. A cancelled boot returns `Ok`, and
    /// the caller reads the token.
    async fn bounded_boot<S>(
        &self,
        sink: &S,
        launch: &SandboxLaunch<'_>,
        cancel: &CancellationToken,
    ) -> Result<(), SandboxLaunchError>
    where
        S: LogSink + Clone + Send + Sync + 'static,
    {
        let bounded = tokio::time::timeout(self.boot_bound, self.boot(sink, launch));
        tokio::select! {
            biased;
            () = until_cancelled(cancel) => {
                logging::log_info(
                    sink,
                    &BUFFER,
                    &DOMAINS,
                    "sandbox VM boot cancelled",
                    log_fields! { "vm" => launch.vm, "image" => launch.spec.image.as_str() },
                );
                Ok(())
            }
            result = bounded => match result {
                Ok(result) => result,
                Err(_) => {
                    self.runtime.stop(launch.vm).await;
                    Err(self.failed(
                        sink,
                        launch.vm,
                        &launch.spec.image,
                        SandboxFailureCause::BootFailed,
                        format!(
                            "the VM did not boot in {} minutes",
                            self.boot_bound.as_secs() / 60
                        ),
                    ))
                }
            },
        }
    }

    /// EAC-FR-QULL / EAC-FR-ASNS / EAC-FR-IGBY: boot from the export of the
    /// image the verified Docker backend holds, and from a registry where the
    /// backend answers that it does not hold it, or where no backend is
    /// verified. EAC-FR-FNMI: an image that the project builds from its own
    /// Dockerfile never boots from a registry when the backend does not
    /// answer, because the sandbox runtime can hold an old image under the
    /// same reference.
    async fn boot<S>(&self, sink: &S, launch: &SandboxLaunch<'_>) -> Result<(), SandboxLaunchError>
    where
        S: LogSink + Clone + Send + Sync + 'static,
    {
        let image = launch.spec.image.as_str();
        let local = match launch.exporter.as_ref() {
            Some(exporter) => match exporter.image_id(image).await {
                Ok(id) => Some((exporter, id)),
                Err(ImageIdError::Unavailable(message)) if launch.built_locally => {
                    return Err(self.failed(
                        sink,
                        launch.vm,
                        image,
                        SandboxFailureCause::DockerBackendUnavailable,
                        message,
                    ));
                }
                Err(error) => {
                    logging::log_info(
                        sink,
                        &BUFFER,
                        &DOMAINS,
                        match error {
                            ImageIdError::Absent(_) => {
                                "sandbox image is not in the Docker backend, booting from a registry"
                            }
                            ImageIdError::Unavailable(_) => {
                                "Docker backend did not answer for a registry image, booting from a registry"
                            }
                        },
                        log_fields! {
                            "vm" => launch.vm,
                            "image" => image,
                            "message" => error.message(),
                        },
                    );
                    None
                }
            },
            None => None,
        };
        let Some((exporter, id)) = local else {
            return self.boot_from_registry(sink, launch).await;
        };
        let cache = images::ExportCache::new(launch.fs, launch.export_root.clone());
        let (archive, hit) =
            cache.ensure(image, &id, exporter.as_ref()).await.map_err(|message| {
                self.failed(sink, launch.vm, image, SandboxFailureCause::ImageExportFailed, message)
            })?;
        logging::log_info(
            sink,
            &BUFFER,
            &DOMAINS,
            if hit {
                "sandbox image export reused from the cache"
            } else {
                "sandbox image exported"
            },
            log_fields! { "vm" => launch.vm, "image" => image, "image_id" => id.as_str() },
        );
        let loaded = images::export_reference(image, &id);
        let load = self
            .with_catalog_retry(sink, launch, Some(&id), || {
                self.runtime.load_export(&archive, &loaded)
            })
            .await;
        if let Err(error) = load {
            let (cause, message) = match error {
                BootError::Failed(cause, message) => (cause, message),
                BootError::ImageNotFound(message) => {
                    (SandboxFailureCause::ImageLoadFailed, message)
                }
                BootError::Catalog(message) => (SandboxFailureCause::RuntimeCatalogFailed, message),
            };
            return Err(self.failed(sink, launch.vm, image, cause, message));
        }
        let from = BootImage::Loaded(loaded);
        let booted = self
            .with_catalog_retry(sink, launch, Some(&id), || {
                self.runtime.boot(launch.vm, launch.spec, &from)
            })
            .await;
        match booted {
            Ok(()) => {
                logging::log_info(
                    sink,
                    &BUFFER,
                    &DOMAINS,
                    "sandbox VM booted from the exported image",
                    log_fields! {
                        "vm" => launch.vm,
                        "image" => image,
                        "image_id" => id.as_str(),
                        "cpus" => launch.spec.cpus,
                        "memory_gib" => launch.spec.memory_gib,
                    },
                );
                Ok(())
            }
            // EAC-FR-NCSA: the runtime does not find the export it loaded.
            Err(BootError::ImageNotFound(message)) => Err(self.failed(
                sink,
                launch.vm,
                image,
                SandboxFailureCause::ImageLoadFailed,
                message,
            )),
            Err(BootError::Catalog(message)) => Err(self.failed(
                sink,
                launch.vm,
                image,
                SandboxFailureCause::RuntimeCatalogFailed,
                message,
            )),
            Err(BootError::Failed(cause, message)) => {
                Err(self.failed(sink, launch.vm, image, cause, message))
            }
        }
    }

    /// EAC-FR-QULL: boot from the configured reference, which the sandbox
    /// runtime pulls through a registry where it does not hold it.
    async fn boot_from_registry<S>(
        &self,
        sink: &S,
        launch: &SandboxLaunch<'_>,
    ) -> Result<(), SandboxLaunchError>
    where
        S: LogSink + Clone + Send + Sync + 'static,
    {
        let image = launch.spec.image.as_str();
        let registry = BootImage::Registry(image.to_string());
        let booted = self
            .with_catalog_retry(sink, launch, None, || {
                self.runtime.boot(launch.vm, launch.spec, &registry)
            })
            .await;
        match booted {
            Ok(()) => {
                logging::log_info(
                    sink,
                    &BUFFER,
                    &DOMAINS,
                    "sandbox VM booted from the registry image",
                    log_fields! {
                        "vm" => launch.vm,
                        "image" => image,
                        "cpus" => launch.spec.cpus,
                        "memory_gib" => launch.spec.memory_gib,
                        "block_local_network" => launch.spec.network.block_local_network,
                    },
                );
                Ok(())
            }
            Err(BootError::Failed(cause, message)) => {
                Err(self.failed(sink, launch.vm, image, cause, message))
            }
            // EAC-FR-NCSA: in no registry and in no verified Docker backend.
            Err(BootError::ImageNotFound(message)) => Err(self.failed(
                sink,
                launch.vm,
                image,
                SandboxFailureCause::ImageUnavailable,
                message,
            )),
            Err(BootError::Catalog(message)) => Err(self.failed(
                sink,
                launch.vm,
                image,
                SandboxFailureCause::RuntimeCatalogFailed,
                message,
            )),
        }
    }

    /// EAC-FR-WTFH / EAC-FR-LYGN: write the gateway pin of `launch`, where it
    /// differs from what the VM holds. A reused VM pins public addresses and
    /// the addresses it booted with only, because its egress rules are those of
    /// its boot.
    async fn pin(
        &self,
        vm: &str,
        launch: &SandboxLaunch<'_>,
        booted: &mut Booted,
    ) -> Result<(), String> {
        let Some(route) = launch.gateway else {
            return Ok(());
        };
        let network = &booted.spec.network;
        let text = route.hosts_text(|address| {
            !network.block_local_network
                || gateway::is_public(address)
                || network.gateway_addresses.contains(&address)
        });
        if booted.pins.as_deref() == Some(text.as_str()) {
            return Ok(());
        }
        self.runtime.pin_hosts(vm, &text).await?;
        booted.pins = Some(text);
        Ok(())
    }

    /// EAC-FR-FUNB: every failure is an `ERROR` naming the cause and the
    /// runtime's own message.
    pub(super) fn failed<S>(
        &self,
        sink: &S,
        vm: &str,
        image: &str,
        cause: SandboxFailureCause,
        message: String,
    ) -> SandboxLaunchError
    where
        S: LogSink + Clone + Send + Sync + 'static,
    {
        logging::log_error(
            sink,
            &BUFFER,
            &DOMAINS,
            "sandbox VM could not be established",
            log_fields! {
                "vm" => vm,
                "image" => image,
                "cause" => cause.as_str(),
                "message" => message.as_str(),
            },
        );
        SandboxLaunchError::Sandbox(SandboxFailure { cause, message })
    }

    /// EAC-FR-ABHG: stop the VM of one scope, waiting for a launch that runs in
    /// it to end first.
    pub async fn stop(&self, vm: &str) {
        self.stop_when(vm, || true).await;
    }

    /// EAC-FR-LQRI: stop the VM of one scope where `still_idle` answers true.
    /// It waits for a launch that runs in the VM to end first, and it asks
    /// `still_idle` only after that, while it holds the VM. Returns whether a
    /// VM stopped.
    pub async fn stop_when(&self, vm: &str, still_idle: impl FnOnce() -> bool) -> bool {
        let slot = {
            let slots = self.slots.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            slots.get(vm).cloned()
        };
        let Some(slot) = slot else {
            return false;
        };
        let mut booted = slot.lock().await;
        if booted.is_none() || !still_idle() {
            return false;
        }
        *booted = None;
        self.runtime.stop(vm).await;
        true
    }

    /// EAC-FR-ABHG: stop every VM this pool booted. A launch that runs is not
    /// waited for: the caller stops the runs before it stops the VMs, and a
    /// shutdown must not wait on a turn.
    pub async fn stop_all(&self) {
        self.epoch.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.stop_slots(|_| true).await;
    }

    /// EAC-FR-ABHG: stop the VMs of one project and no other. A project that
    /// closes stops its own VMs; the runs of the other open projects go on.
    pub async fn stop_project(&self, project_key: &str) {
        let prefix = vm_prefix(project_key);
        {
            let mut epochs =
                self.project_epochs.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            *epochs.entry(prefix.clone()).or_insert(0) += 1;
        }
        self.stop_slots(|vm| vm.starts_with(&prefix)).await;
    }

    /// The stop epoch a VM is in: the stops of every VM and the stops of its
    /// own project.
    pub(super) fn epoch_of(&self, vm: &str) -> u64 {
        let all = self.epoch.load(std::sync::atomic::Ordering::SeqCst);
        let epochs = self.project_epochs.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        all + epochs.get(project_part(vm)).copied().unwrap_or(0)
    }

    async fn stop_slots(&self, wanted: impl Fn(&str) -> bool) {
        let slots: Vec<(String, Slot)> = {
            let slots = self.slots.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            slots
                .iter()
                .filter(|(vm, _)| wanted(vm))
                .map(|(vm, slot)| (vm.clone(), slot.clone()))
                .collect()
        };
        for (vm, slot) in slots {
            let booted = match slot.try_lock() {
                Ok(mut booted) => booted.take().is_some(),
                // A launch holds the slot; its VM is running.
                Err(_) => true,
            };
            if booted {
                self.runtime.stop(&vm).await;
            }
        }
    }

    /// The VMs this pool holds as booted, for a test to read.
    #[cfg(test)]
    pub fn booted(&self, vm: &str) -> Option<SandboxSpec> {
        let slot = self.slot(vm);
        let booted = slot.try_lock().ok()?.clone();
        booted.map(|booted| booted.spec)
    }
}
