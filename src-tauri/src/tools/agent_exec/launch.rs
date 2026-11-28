//! The launch itself: one call to `execute_agent_cli` from the point the task
//! document is read to the point a normalized result is returned.
//!
//! Split out of `agent_exec.rs` for size alone. Everything here is a method of
//! [`AgentCliExecutor`] and reads the module's own private items through
//! `super`.

use std::path::PathBuf;
use std::time::Instant;

use super::final_event::FinalEventRule;
use super::launch_outcome::{cancelled_before_launch, remove_confirmed, resume_unavailable};
use super::*;

impl AgentCliExecutor {
    pub(super) async fn launch<S>(
        &self,
        sink: &S,
        context: &LaunchContext<'_>,
        request: AgentExecutionRequest,
        started: Instant,
    ) -> Result<AgentExecution, AgentExecutionError>
    where
        S: LogSink + Clone + Send + Sync + 'static,
    {
        // --- 1. The task document, before anything external is touched ------
        request.task.validate().map_err(AgentExecutionError::TaskInvalid)?;
        let stdin_bytes =
            request.task.to_stdin_bytes().map_err(AgentExecutionError::RequestTooLarge)?;

        // --- 2. The integration, resolved by the executor itself ------------
        //
        // EAC-FR-03: the executor calls AIC, never the caller. A caller cannot
        // pre-resolve and hand in a vendor, because there is no field for one.
        let invocation = agentic::resolve_agentic_invocation(
            context.store,
            context.integrations,
            context.project_key,
            // EAC-FR-IRRD: which of the author's own model and effort
            // selections apply to this turn. The kind is the whole of what
            // the caller says about either; both are read here from the
            // resolved integration.
            Some(request.turn_kind.selection_key()),
        )
        .map_err(AgentExecutionError::IntegrationUnresolved)?;

        let (vendor, model_id, effort_id) = match invocation {
            AgenticInvocation::Cli {
                vendor,
                model_id,
                effort_id,
                // EAC-FR-04 note: `binary_path` is deliberately dropped here. A
                // stored path is AIC's verification and detection datum
                // (AIC-FR-05); the executor runs a pinned image rather than
                // whatever happens to be installed on this machine.
                ..
            } => (vendor, model_id, effort_id),
            AgenticInvocation::Api { vendor, .. } => {
                return Err(AgentExecutionError::UnsupportedIntegration(vendor));
            }
        };

        let descriptor = descriptor::descriptor_for(&vendor)
            .ok_or_else(|| AgentExecutionError::UnsupportedIntegration(vendor.clone()))?;
        // EAC-FR-38: the image is the one the open project commits for this
        // vendor, used directly. There is no fallback to a shipped vendor image
        // and no manifest digest to pin by, so a project that configures none
        // launches nothing — before a credential is requested and before any
        // container is created.
        // EAC-FR-GOAR: a dev container names no vendor image.
        let devcontainer = match &context.devcontainer {
            Some(Ok(launch)) => Some(launch),
            Some(Err(message)) => {
                // DVC-FR-ATEO: the message is the application's own sentence.
                logging::log_error(
                    sink,
                    &BUFFER,
                    &[Domain::Ai, Domain::Backend],
                    "dev container could not start",
                    log_fields! { "cause" => "devcontainer_start_failed", "reason" => message.as_str() },
                );
                let failure = DevcontainerFailure::StartFailed(message.clone());
                return Err(AgentExecutionError::DevcontainerLaunchFailed(failure));
            }
            None => None,
        };
        let image = match devcontainer {
            Some(_) => String::new(),
            None => context
                .images
                .image_for(&vendor)
                .map_err(AgentExecutionError::VendorImageUnresolved)?,
        };

        // CCP-FR-05: an effort identifier the pinned CLI would refuse is dropped
        // here rather than generated into a vector. Passing it through would
        // create a container that the CLI then rejects for an argument the
        // application chose, which costs a launch to learn nothing.
        let effort_id = effort_id.filter(|effort| {
            let supported = descriptor.effort_supported(effort);
            if !supported {
                logging::log_warn(
                    sink,
                    &BUFFER,
                    &[Domain::Ai, Domain::Backend],
                    "resolved reasoning effort is not one the pinned CLI accepts",
                    log_fields! {
                        "vendor" => vendor.as_str(),
                        "effort" => effort.as_str(),
                    },
                );
            }
            supported
        });

        // --- 3. Resume, before anything is spent on a turn that cannot run ---
        let resume_session = request
            .task
            .resume
            .as_ref()
            .and_then(|r| r.session_id.as_deref())
            .filter(|id| !id.is_empty());
        if resume_session.is_some() && !descriptor.supports_resume() {
            // EAC-FR-30: told, not silently started fresh. A caller that meant
            // to continue a session would otherwise get a turn with no memory
            // of the one before it and no way to know.
            logging::log_warn(
                sink,
                &BUFFER,
                &[Domain::Ai, Domain::Backend],
                "agent session resumption unavailable",
                log_fields! { "vendor" => vendor.as_str() },
            );
            return Ok(resume_unavailable(started));
        }

        // --- 4. The execution directory -------------------------------------
        let execution_directory =
            self.validate_directory(context.fs, &request.execution_directory)?;
        let mount_source = descriptor::mount_source(&execution_directory)
            .ok_or(AgentExecutionError::ExecutionDirectoryInvalid(DirectoryProblem::Unmountable))?;

        // EAC-FR-SNMS: a graduation launch under Microsandbox runs in the
        // scope's VM. Decided before anything is mounted, because the mount set
        // differs (EAC-FR-BJLI).
        let sandboxed = self.sandbox_settings(context, &request)?;

        // --- 5. Launch material, from AIC and nowhere else -------------------
        let credential =
            agentic::resolve_agent_launch_credential(context.store, context.integrations, &vendor)
                .map_err(AgentExecutionError::CredentialUnavailable)?;

        // EAC-FR-IGXZ: the two Codex modes keep sessions in different
        // directories, and this CLI starts a fresh session silently for an
        // identifier it cannot find (CDX-FR-22). A resume recorded under the
        // other mode is therefore refused here, before any container exists.
        let codex_auth_mode = credential.codex_auth_mode();
        if let (Some(mode), Some(_)) = (codex_auth_mode, resume_session) {
            let recorded = credential::recorded_codex_mode(
                request.task.resume.as_ref().and_then(|r| r.continuation_token.as_deref()),
            );
            if recorded != mode {
                logging::log_warn(
                    sink,
                    &BUFFER,
                    &[Domain::Ai, Domain::Backend],
                    "agent session resumption unavailable after an authentication mode change",
                    log_fields! {
                        "vendor" => vendor.as_str(),
                        "recorded_mode" => recorded.as_str(),
                        "current_mode" => mode.as_str(),
                    },
                );
                return Ok(resume_unavailable(started));
            }
        }

        // EAC-FR-ZKMR: the execution directory alone decides the shape. Where
        // its host path is one a container can be given, the container names it
        // and the application and the turn inside name one string for one file;
        // where it is not, the launch takes the fallback shape and the directory
        // stands at the fixed path.
        let aligned = descriptor::container_path(&execution_directory);
        let workspace = aligned.clone().unwrap_or_else(|| WORKSPACE_TARGET.to_string());
        let mut mounts = vec![BindMount {
            source: mount_source.clone(),
            target: workspace.clone(),
            read_only: false,
        }];
        // EAC-FR-15 / EAC-FR-16 / EAC-FR-QHIU: what the credential gives the
        // container, composed as an interactive terminal composes it.
        // AIC-FR-ISOC: `masked_env` holds the variables whose values a record
        // may not carry. EAC-FR-29 bars a credential's location from a record
        // as firmly as it bars a token, so `masked_paths` keeps a credential
        // mount's paths, to be masked out of a stderr excerpt.
        let credential::CredentialParts {
            mut env_names,
            mut env,
            mut masked_env,
            mounts: credential_mounts,
            mut env_literals,
            masked_paths,
            session_state,
        } = credential::credential_parts(credential)
            .map_err(AgentExecutionError::CredentialUnavailable)?;
        mounts.extend(credential_mounts);

        // EAC-FR-31: a vendor whose session directory is its own gets a
        // dedicated mount. Without it every session dies with the container that
        // created it and a later resume has nothing to continue.
        // EAC-FR-40: held beyond this block, because the supplementary mount is
        // validated against it — a bundle overlapping the session-state
        // directory would sit behind a mount the container may **write** to.
        let mut session_state_dir: Option<PathBuf> = None;
        if let Some((host_dir, env_name, target)) =
            self.session_state_for(context.fs, &vendor, session_state, context.project_key)?
        {
            let source = descriptor::mount_source(&host_dir).ok_or(
                AgentExecutionError::ExecutionDirectoryInvalid(DirectoryProblem::Unmountable),
            )?;
            mounts.push(BindMount { source, target: target.to_string(), read_only: false });
            env_literals.push((env_name.to_string(), target.to_string()));
            session_state_dir = Some(host_dir);
        }

        // --- 5a. EAC-FR-BOXF: the vendor's launch files ----------------------
        //
        // EAC-FR-WBIF: a scanned turn whose instruction holds the milestone
        // block carries the vendor's reminder.
        let milestone_reminder = descriptor.milestone_reminder
            && request.turn_kind.announces_milestones()
            && milestone::instruction_holds_block(&request.task.instruction);
        let argv_files = descriptor.launch_files();
        let mut launch_files_dir: Option<PathBuf> = None;
        if !argv_files.is_empty() {
            let dir = self.launch_files_dir(context.fs, &argv_files)?;
            let source = descriptor::mount_source(&dir).ok_or_else(|| {
                AgentExecutionError::LaunchFailed("launch files: unmountable path".to_string())
            })?;
            mounts.push(BindMount {
                source,
                target: descriptor::LAUNCH_FILES_TARGET.to_string(),
                read_only: true,
            });
            launch_files_dir = Some(dir);
        }

        // --- 5b. EAC-FR-40: the one typed supplementary mount ----------------
        //
        // Validated before any container is created, and every check refuses
        // with `SupplementaryMountInvalid` naming which. Nothing here reads a
        // byte inside the bundle: its contents are the caller's material.
        if let Some(mount) = request.supplementary_mount.as_ref() {
            let host = mount.host_path();
            validate_supplementary_mount(
                context.fs,
                &self.data_roots()?,
                host,
                &mount_source,
                session_state_dir.as_deref(),
                launch_files_dir.as_deref(),
                &masked_paths,
            )?;
            let source = descriptor::mount_source(host).ok_or_else(|| {
                AgentExecutionError::SupplementaryMountInvalid("unmountable path".to_string())
            })?;
            mounts.push(BindMount {
                source,
                target: mount.container_root().to_string(),
                // Read-only, always. Not a caller's to choose.
                read_only: true,
            });
        }

        // --- 5c. EAC-FR-41: repository metadata, masked ----------------------
        //
        // Stated as a launch rule rather than left to follow from the mount
        // set, because the mount set alone does not carry it: a linked
        // worktree's `.git` file happens to name a gitdir outside every mount,
        // a repository whose metadata sits inside the mounted tree does not,
        // and a nested checkout the caller's own work created does not either.
        // A guarantee that holds only while three unrelated things stay true is
        // one nobody can rely on.
        // EAC-FR-41: keyed on **either** condition and not on one alone, so a
        // turn that reached here under the wrong name still cannot read a
        // repository. Masking and the read-only access below are exclusive, and
        // masking wins wherever both would apply.
        let masked =
            request.supplementary_mount.is_some() || request.turn_kind == TurnKind::SemanticRebase;
        if masked {
            let mask = self.empty_mask_dir(context.fs)?;
            for (rel, kind) in repository_metadata_paths(context.fs, &request.execution_directory)?
            {
                // EAC-FR-41: masked by something of its own kind, or the kernel
                // refuses the mount and the repository stays reachable.
                let source = descriptor::mount_source(mask.source_for(kind)).ok_or_else(|| {
                    AgentExecutionError::RepositoryMaskingUnavailable(
                        "the mask cannot be mounted".to_string(),
                    )
                })?;
                mounts.push(BindMount {
                    source,
                    target: format!("{workspace}/{rel}"),
                    read_only: true,
                });
            }
        }

        // --- 5d. EAC-FR-FNFV: repository metadata, mounted read-only ---------
        //
        // A turn that revises or judges a change set has to know what changed in
        // it, and the only alternative to asking Git is reading every file of
        // the working copy whole — which costs more than the judgement and grows
        // with the size of the project rather than with the size of the change.
        //
        // Best-effort by contract: a directory that belongs to no repository, or
        // metadata that cannot be mounted, launches **without** this and returns
        // no error. Repository access is a convenience of a turn and never a
        // precondition of one, which is the opposite of the masking above.
        //
        // EAC-FR-BJLI: a sandbox launch gets the same grant, file mounts and Git
        // environment included, so a turn in a VM reads its change set as a
        // turn in a container does.
        if !masked {
            let granted = if sandboxed.is_some() {
                // EAC-FR-TMQS: the store as a generated directory.
                self.sandbox_repository_mounts(
                    sink,
                    context.fs,
                    &execution_directory,
                    &workspace,
                    aligned.is_some(),
                )
            } else {
                self.repository_mounts(
                    context.fs,
                    &execution_directory,
                    &workspace,
                    aligned.is_some(),
                )
            };
            match granted {
                Some((repository, env, linked)) => {
                    mounts.extend(repository);
                    env_literals.extend(env);
                    crate::logging::log_debug(
                        sink,
                        &crate::logging::BUFFER,
                        // The same two domains every other record of a launch
                        // carries, so neither of the panel's filters misses it.
                        &[crate::logging::Domain::Ai, crate::logging::Domain::Backend],
                        "agent execution reaches its repository read-only",
                        crate::log_fields! {
                            "turn_kind" => request.turn_kind.as_str(),
                            "linked_worktree" => linked,
                            "sandboxed" => sandboxed.is_some(),
                        },
                    );
                }
                // The handled degradation, recorded rather than silent. A turn
                // that read every file whole because it could not reach Git is
                // otherwise a mystery to whoever reads the log afterwards.
                None => crate::logging::log_debug(
                    sink,
                    &crate::logging::BUFFER,
                    &[crate::logging::Domain::Ai, crate::logging::Domain::Backend],
                    "agent execution reaches no repository and reads files instead",
                    crate::log_fields! { "turn_kind" => request.turn_kind.as_str() },
                ),
            }
        }

        // --- 5e. EAC-FR-DKRS / EAC-FR-HWQN: Docker-in-Docker -----------------
        //
        // The application read the settings; nothing the model wrote reaches
        // this point. A socket that is not usable fails the launch before any
        // container exists, and the group is read from the socket here, at
        // every launch, so a recreated socket never leaves a stale group.
        //
        // EAC-FR-DKRS: a masked turn gets none of it. The socket reaches the
        // host repository that the masking of step 5c hides, so a masked turn
        // is launched as though the setting were off.
        // EAC-FR-DARS: a sandbox launch gets none of these additions, and the
        // socket check does not run. EAC-FR-QMRW: where its VM runs a Docker
        // daemon of its own, the process reaches it through `DOCKER_HOST`.
        let dind_settings = &context.docker_in_docker;
        let vm_daemon = sandboxed.is_some()
            && crate::isolation::runs_docker_daemon(
                dind_settings.enabled,
                dind_settings.under_microsandbox,
            );
        // EAC-FR-GOAR: a dev container gets Docker from its own config only.
        let mut dind = if masked || sandboxed.is_some() || devcontainer.is_some() {
            docker_in_docker::DockerInDockerAdditions::default()
        } else {
            docker_in_docker::additions(&context.docker_in_docker)?
        };
        if context.docker_in_docker.enabled
            && !masked
            && sandboxed.is_none()
            && devcontainer.is_none()
        {
            logging::log_info(
                sink,
                &BUFFER,
                &[Domain::Ai, Domain::Backend],
                "agent execution reaches the host Docker daemon through its socket",
                log_fields! {
                    "turn_kind" => request.turn_kind.as_str(),
                    "host_gateway" => context.docker_in_docker.host_gateway,
                },
            );
        }
        mounts.extend(dind.mounts);
        env_literals.extend(dind.env_literals);
        // EAC-FR-WQNH: a long check runs to its end, whatever the image and the project set.
        env_literals.extend(descriptor::bash_timeouts(descriptor.vendor, &env_names));
        if vm_daemon {
            env_literals.push((
                descriptor::DOCKER_HOST_ENV.to_string(),
                descriptor::VM_DOCKER_HOST_VALUE.to_string(),
            ));
        }

        // --- 6. The runtime --------------------------------------------------
        //
        // EAC-FR-SNMS: a sandbox launch reaches no Docker runtime here. The
        // verified Docker backend is read only by its export fallback.
        let runtime = match (&sandboxed, devcontainer) {
            (None, None) => Some(self.runtime_for(context.store)?),
            _ => None,
        };
        if let Some(runtime) = &runtime {
            if runtime.ensure_available().await.is_err() {
                // EAC-FR-37: what was run and where it was looked for. Without it a
                // machine whose runtime is installed and running reports having
                // none, and the author is left to guess at the difference between
                // an absent runtime, a stopped one, and one this process cannot
                // reach — three different corrections behind one sentence.
                logging::log_warn(
                    sink,
                    &BUFFER,
                    &[Domain::Backend],
                    "no container runtime answered",
                    log_fields! {
                        "program" => runtime.resolved_program().unwrap_or_default(),
                        "searched" => descriptor::docker_search_paths(),
                        "path" => std::env::var("PATH").unwrap_or_default(),
                    },
                );
                return Err(AgentExecutionError::RuntimeUnavailable);
            }

            // EAC-FR-38: where the configured image is absent from the local image
            // store the backend may ask Docker to pull that reference, and a pull
            // that cannot find or fetch it is `ImageUnavailable`. `ensure_image`
            // inspects before it pulls, so an image the author built locally runs
            // without a registry ever being reached.
            // EAC-FR-GRVN: the pull has its own bound and the launch's token.
            let ready = super::image_pull::ensure_image(
                sink,
                runtime.as_ref(),
                &image,
                &request.cancellation,
            )
            .await
            .map_err(|error| match error {
                RuntimeError::ImageUnavailable => {
                    AgentExecutionError::ImageUnavailable(vendor.clone())
                }
                RuntimeError::Unavailable => AgentExecutionError::RuntimeUnavailable,
                RuntimeError::LaunchFailed(reason) => AgentExecutionError::LaunchFailed(reason),
            })?;
            if ready == super::image_pull::ImageReady::Cancelled {
                // EAC-FR-25: a cancel during the pull is a cancelled run. No
                // container was created, so there is nothing to remove.
                logging::log_info(
                    sink,
                    &BUFFER,
                    &[Domain::Ai, Domain::Backend],
                    "agent execution finished",
                    log_fields! {
                        "vendor" => vendor.as_str(),
                        "outcome" => ProcessOutcome::Cancelled.as_str(),
                        "duration_ms" => started.elapsed().as_millis() as u64,
                    },
                );
                return Ok(cancelled_before_launch(started));
            }
        }

        // --- 7. The invocation ------------------------------------------------
        let (host_uid, host_gid) = descriptor::host_ids();

        // EAC-FR-GKSW / EAC-FR-QWNT: the socket group as a container of this
        // image sees it, read now that the image is present.
        if let (Some(runtime), Some(source)) = (&runtime, dind.socket_source.clone()) {
            let probe = SocketGroupProbe {
                image: image.clone(),
                socket_source: source,
                host_uid,
                host_gid,
            };
            let host_group = dind.groups.first().copied().unwrap_or(host_gid);
            let group = docker_in_docker::container_socket_group(
                sink,
                runtime.as_ref(),
                &probe,
                host_group,
                request.cancellation.clone(),
            )
            .await;
            dind.groups = vec![group];
        }

        // EAC-FR-21: a vendor that lets the executor name the session is given
        // one before it runs, so the turn's identity is known rather than
        // recovered afterwards. A vendor that only reports its own gets none,
        // and the value below is never placed in its vector.
        let assigned_session_id = descriptor::new_session_id();

        let vendor_args = descriptor.argv(&descriptor::ArgvRequest {
            model_id: model_id.as_deref(),
            effort_id: effort_id.as_deref(),
            assigned_session_id: &assigned_session_id,
            resume_session,
            // EAC-FR-43: the shape the caller named for its own answer, which
            // the vendor enforces where its CLI can.
            result_contract: request.task.result_contract,
            // EAC-FR-WBIF: where the reminder stands is the vendor's protocol
            // (CCP-FR-WZJS, CDX-FR-OQVA).
            milestone_reminder,
        });
        // EAC-FR-OWPP: a variable the executor sets itself is not overridden by
        // one of the launch environment. The name is logged and the value is not.
        let dropped = launch_env::drop_executor_set_variables(
            &mut env_names,
            &mut env,
            &mut masked_env,
            &env_literals,
        );
        if !dropped.is_empty() {
            logging::log_warn(
                sink,
                &BUFFER,
                &[Domain::Ai, Domain::Backend],
                "agent launch variable not passed because the executor sets it",
                log_fields! { "variables" => dropped.join(",") },
            );
        }
        let container_name = descriptor::unique_container_name();
        // EAC-FR-10 / EAC-FR-39: one specification, composed from the
        // descriptor, the named constants, and the project's image. The Docker
        // CLI backend renders it into the `docker run` vector below; the Docker
        // Engine backend creates and starts the same specification over its own
        // connection.
        let container = descriptor::ContainerSpec {
            name: container_name.clone(),
            image: image.clone(),
            host_uid,
            host_gid,
            workdir: workspace.clone(),
            mounts: mounts.clone(),
            groups: dind.groups,
            extra_hosts: dind.extra_hosts,
            env_names: env_names.clone(),
            env_literals: env_literals.clone(),
            vendor_args: vendor_args.clone(),
            entrypoint: None,
            network: descriptor::NETWORK,
        };
        // EAC-FR-DWBS: the VM of this launch's scope, named from the project
        // and the queue.
        let vm = request
            .sandbox_scope
            .as_ref()
            .filter(|_| sandboxed.is_some())
            .map(|scope| sandbox::vm_name(context.project_key, scope));
        let (program, argv) = match &vm {
            Some(vm) => {
                (super::sandbox_launch::SANDBOX_PROGRAM, Self::sandbox_invocation(vm, &container))
            }
            None => (descriptor::DOCKER_PROGRAM, container.docker_run_args()),
        };

        // EAC-FR-29: everything this launch handed the container that a record
        // may not carry — the secrets in its environment, the credential paths
        // that are a credential's location rather than its value, and the
        // session identities. Assembled once and used by every masked thing
        // below it, so the observer and the failure excerpt cannot come to
        // disagree about what a record may say.
        let secrets: Vec<String> = env
            .iter()
            .filter(|(name, _)| masked_env.contains(name.as_str()))
            .map(|(_, value)| value.expose().to_string())
            .chain(masked_paths.iter().cloned())
            .chain(std::iter::once(assigned_session_id.clone()))
            .chain(resume_session.map(str::to_string))
            .collect();

        logging::log_info(
            sink,
            &BUFFER,
            &[Domain::Ai, Domain::Backend],
            "agent execution starting",
            log_fields! {
                "vendor" => vendor.as_str(),
                // Which container this turn is in, so a record can be lined up
                // against `docker ps` while it runs and against a leftover
                // afterwards. Generated, and not sensitive.
                "container" => container_name.as_str(),
                "resumed" => resume_session.is_some(),
                // EAC-FR-15 / AIC-FR-SXVA: the names of the variables passed to
                // the container, so a reader can see which ones a turn had.
                // Names only: a value is never logged.
                "variables" => env_names.join(","),
                // EAC-FR-ZKMR: which shape this launch took. Every path a turn
                // reports means one thing in the aligned shape and another in
                // the fallback one, so a reader who does not know which is
                // reading those paths without knowing what they name. A boolean
                // of this module's own, and not a path.
                "paths_aligned" => aligned.is_some(),
                // EAC-FR-43: which shape this turn's answer is held to, so a
                // reader can tell an answer the vendor validated from one
                // nobody did. An identifier of a closed set, and not sensitive.
                "result_contract" => request
                    .task
                    .result_contract
                    .map(|contract| contract.as_str().to_string()),
                "timeout_ms" => request.task.execution.timeout_ms,
                "task_bytes" => stdin_bytes.len(),
                // EAC-FR-SNMS: whether this turn runs in a micro VM.
                "isolation" => if sandboxed.is_some() { "microsandbox" } else { "none" },
                // EAC-FR-BOXF: how many fixed files the vector names. A count,
                // never their text.
                "launch_files" => argv_files.len(),
                // EAC-FR-IGXZ: which Codex mode the turn runs under. A mode
                // name, never the credential.
                "auth_mode" => codex_auth_mode.map(|mode| mode.as_str().to_string()),
            },
        );

        // EAC-FR-CPEP: the run is cancelled through a token linked to the
        // caller's, so a durable failure never sets the caller's own flag.
        let run_cancel = request.cancellation.linked();
        let observer = LaunchObserver {
            descriptor,
            carry_len: protocol::longest_secret(
                &secrets.iter().map(String::as_str).collect::<Vec<_>>(),
            )
            .saturating_sub(1),
            secrets,
            sink: request.activity.as_ref(),
            durable: request.durable_output.as_ref(),
            cancel: run_cancel.clone(),
            durable_failure: std::sync::Mutex::new(None),
            log: sink.clone(),
            logs_activity: request.supplementary_mount.is_none(),
            milestones: request
                .turn_kind
                .announces_milestones()
                .then(|| std::sync::Mutex::new(milestone::MilestoneState::default())),
            vendor: vendor.clone(),
            container: container_name.clone(),
            carry: std::sync::Mutex::new((Vec::new(), Vec::new())),
        };

        // EAC-FR-34: the invocation and the task, before the run that answers
        // them. What was asked and how it was asked are the first two questions
        // anybody debugging a turn has, and neither is recoverable afterwards —
        // the container is gone and the argv was never written down.
        //
        // The summary is cut from the *masked* text, not from the raw text.
        // A summary is a shortened line rather than a different one, so text
        // that a payload may not carry a summary may not carry either — and a
        // cut applied before the mask only hides a credential when the cut
        // happens to fall in front of it, which is chance rather than a rule
        // (EAC-FR-29).
        let argv_text = observer.mask(&argv.join(" "));
        let (payload, payload_truncated) = bounded_payload(&argv_text);
        observer.emit(AgentActivityEvent {
            at: crate::notes::now_rfc3339(),
            channel: CHANNEL_EXECUTOR,
            kind: descriptor::ActivityKind::Invocation.as_str(),
            summary: descriptor::summary_line(&format!("{program} {argv_text}")),
            payload,
            payload_truncated,
        });
        let task_text = observer.mask(&String::from_utf8_lossy(&stdin_bytes));
        let (payload, payload_truncated) = bounded_payload(&task_text);
        observer.emit(AgentActivityEvent {
            at: crate::notes::now_rfc3339(),
            channel: CHANNEL_EXECUTOR,
            kind: descriptor::ActivityKind::Task.as_str(),
            summary: descriptor::summary_line(&observer.mask(&request.task.instruction)),
            payload,
            payload_truncated,
        });

        // EAC-FR-HZIE / EAC-FR-QHAY: the vendor's final event, where it declares
        // one.
        let final_event = FinalEventRule::for_vendor(descriptor.final_event);
        let (outcome, container_removed) = match (&runtime, &sandboxed, &vm, &request.sandbox_scope)
        {
            // EAC-FR-GOAR: one exec in the scope's dev container, which stays.
            _ if devcontainer.is_some() => {
                let run = super::devcontainer_launch::DevcontainerRun {
                    launch: devcontainer.expect("matched above"),
                    scope: request.sandbox_scope.as_ref(),
                    vendor: &vendor,
                    worktree: &workspace,
                    aligned: aligned.is_some(),
                    mounts: &mounts[1..],
                    env: &env,
                    env_names: &env_names,
                    env_literals: &env_literals,
                    vendor_args: &vendor_args,
                    stdin: &stdin_bytes,
                    timeout: Duration::from_millis(request.task.execution.timeout_ms),
                    cancel: run_cancel.clone(),
                    observer: &observer,
                    final_event,
                };
                let outcome = self.run_in_devcontainer(sink, context, run).await?;
                // DVC-FR-TQHM: the turn's processes are the container here.
                let ended = !outcome.stop_unconfirmed;
                (outcome, ended)
            }
            (None, Some(settings), Some(vm), Some(scope)) => {
                // EAC-FR-PZNB: the VM outlives the call, and the end of the
                // process is what a sandbox launch confirms.
                let outcome = self
                    .run_in_sandbox(
                        sink,
                        context,
                        vm,
                        super::sandbox_launch::SandboxRun {
                            settings,
                            scope,
                            turn_kind: request.turn_kind,
                            image: &image,
                            mounts: &mounts,
                            container: &container,
                            env: &env,
                            stdin: &stdin_bytes,
                            timeout: Duration::from_millis(request.task.execution.timeout_ms),
                            cancel: run_cancel.clone(),
                            observer: &observer,
                            final_event,
                        },
                    )
                    .await?;
                (outcome, true)
            }
            (Some(runtime), _, _, _) => {
                let outcome = runtime
                    .run(RunRequest {
                        argv: &argv,
                        container: Some(&container),
                        env: &env,
                        stdin: &stdin_bytes,
                        timeout: Duration::from_millis(request.task.execution.timeout_ms),
                        cancel: run_cancel.clone(),
                        stdout_limit: protocol::LIMIT_STDOUT,
                        stderr_limit: protocol::LIMIT_STDERR,
                        observer: Some(&observer),
                        final_event,
                    })
                    .await;
                // EAC-FR-24: a kill that the runtime refused. The forced
                // removal below still asks for the container to go.
                if outcome.as_ref().is_ok_and(|ran| ran.stop_unconfirmed) {
                    logging::log_warn(
                        sink,
                        &BUFFER,
                        &[Domain::Ai, Domain::Backend],
                        "agent container kill was not confirmed",
                        log_fields! {
                            "vendor" => vendor.as_str(),
                            "container" => container_name.as_str(),
                        },
                    );
                }

                // EAC-FR-26: removal is confirmed on *every* path out, including the
                // one where the run itself failed. `--rm` handles a clean exit; a
                // killed client does not necessarily take the container with it.
                // The answer is not discarded. A removal that fails means a container
                // is still running under a name that will never be reused, holding the
                // worktree mount and — for Claude Code — a live token in its
                // environment. Nothing here can clean that up on the caller's behalf,
                // but it is exactly the kind of handled failure that is invisible
                // unless it is reported (EAC-FR-29), so it is logged and returned.
                let container_removed =
                    remove_confirmed(sink, runtime.as_ref(), &container_name).await;
                if !container_removed {
                    logging::log_error(
                        sink,
                        &BUFFER,
                        &[Domain::Ai, Domain::Backend],
                        "agent container could not be removed",
                        log_fields! {
                            "vendor" => vendor.as_str(),
                            // The generated name, which is not sensitive and is the one
                            // thing that makes the leftover findable by hand.
                            "container" => container_name.as_str(),
                        },
                    );
                }

                let outcome = outcome.map_err(|error| match error {
                    RuntimeError::Unavailable => AgentExecutionError::RuntimeUnavailable,
                    RuntimeError::ImageUnavailable => {
                        AgentExecutionError::ImageUnavailable(vendor.clone())
                    }
                    RuntimeError::LaunchFailed(reason) => AgentExecutionError::LaunchFailed(reason),
                })?;
                (outcome, container_removed)
            }
            _ => return Err(AgentExecutionError::RuntimeUnavailable),
        };

        // EAC-FR-ZVRP: a run stopped for a durable failure is reported as that
        // failure, whatever the process outcome was. It is returned after the
        // container removal above, so nothing is left running behind it.
        if let Some(failure) = observer.take_durable_failure() {
            // EAC-FR-ZVRP: the failure says what the removal established.
            return Err(AgentExecutionError::DurableOutputFailed(DurableOutputFailure {
                container_removed,
                ..failure
            }));
        }

        // --- 8. What the run means --------------------------------------------
        // The identity is asserted back only where the executor supplied it: on
        // a resumed turn the session is the vendor's own, and there is nothing
        // of ours for it to have to match.
        let expected_session_id = (descriptor.assigns_session_id() && resume_session.is_none())
            .then_some(assigned_session_id.as_str());

        let ended_after_final_event = outcome.end == RunEnd::EndedAfterFinalEvent;
        let mut execution = self.interpret(
            descriptor,
            outcome,
            started,
            container_removed,
            expected_session_id,
            request.task.result_contract,
        );
        // EAC-FR-KBVA: a failed run carries what the vendor said about it,
        // masked as every other path out of this tool is (EAC-FR-29). A
        // semantic-rebase execution gives no stream excerpt anywhere
        // (EAC-FR-42), so it carries none.
        if execution.refusal == Some(EnvelopeInvalid::VendorRunFailed) && observer.logs_activity {
            execution.vendor_failure = execution
                .stdout
                .as_utf8()
                .and_then(|text| descriptor.reported_failure(text))
                .and_then(|message| {
                    protocol::vendor_failure_line(&message, &observer.secret_refs())
                });
        }
        // EAC-FR-IGXZ: a Codex session says which mode it ran under, whatever
        // the envelope reported, so a later resume can tell.
        if let (Some(mode), Some(session)) = (codex_auth_mode, execution.session.as_mut()) {
            session.continuation_token = Some(mode.as_str().to_string());
        }
        if ended_after_final_event {
            super::finish::warn_stopped_after_answer(sink, &vendor, &container_name);
        }

        // EAC-FR-30's last clause. One pinned vendor cannot fail a resume: asked
        // to continue a session it no longer holds, it starts a fresh one and
        // reports success (`CDX-FR-22`). The only thing that distinguishes the
        // two is the identity the run came back with, so that is what decides
        // it rather than the run's own verdict — otherwise a caller believes it
        // continued a conversation that in fact began again with no memory.
        if let (Some(asked), Some(got)) =
            (resume_session, execution.session.as_ref().and_then(|s| s.session_id.as_deref()))
        {
            if asked != got {
                logging::log_warn(
                    sink,
                    &BUFFER,
                    &[Domain::Ai, Domain::Backend],
                    "agent session resumption did not continue the requested session",
                    log_fields! { "vendor" => vendor.as_str() },
                );
                execution.resume_unavailable = true;
            }
        }

        logging::log_info(
            sink,
            &BUFFER,
            &[Domain::Ai, Domain::Backend],
            "agent execution finished",
            log_fields! {
                "vendor" => vendor.as_str(),
                "container" => container_name.as_str(),
                "outcome" => execution.process_outcome.as_str(),
                "exit_code" => execution.exit_code,
                "agent_outcome" => execution
                    .response
                    .as_ref()
                    .map(|r| serde_json::to_value(r.outcome).unwrap_or(serde_json::Value::Null)),
                "stdout_truncated" => execution.stdout.truncated,
                "stderr_truncated" => execution.stderr.truncated,
                "duration_ms" => execution.duration_ms,
            },
        );
        // EAC-FR-THUT: the run's own channel says how the run ended, so a
        // watched turn that was stopped does not just end mid-command. The
        // line holds counts and codes alone, so it needs no mask.
        let finished = super::finish::finished_line_of(
            &execution,
            request.task.execution.timeout_ms,
            ended_after_final_event,
        );
        observer.emit(AgentActivityEvent {
            at: crate::notes::now_rfc3339(),
            channel: CHANNEL_EXECUTOR,
            kind: descriptor::ActivityKind::Finished.as_str(),
            summary: finished.clone(),
            payload: finished,
            payload_truncated: false,
        });
        // EAC-FR-DWGS: the `finished` activity is the last one a durable sink
        // is given, and its failure is the call's failure (EAC-FR-ZVRP).
        if let Some(failure) = observer.take_durable_failure() {
            // EAC-FR-ZVRP: the failure says what the removal established.
            return Err(AgentExecutionError::DurableOutputFailed(DurableOutputFailure {
                container_removed,
                ..failure
            }));
        }
        if execution.process_outcome != ProcessOutcome::Completed {
            // EAC-FR-29: the excerpt is masked against everything this launch
            // handed the container that a record may not carry — the secrets in
            // its environment, the credential paths that are a credential's
            // location rather than its value, and the session identities. The
            // session ids are here because EAC-FR-29 bars a session or resume
            // field from *any* record without exception, and a CLI that cannot
            // find a session names it in the sentence that says so — which is
            // exactly the sentence this excerpt exists to carry.
            // EAC-FR-42: an execution carrying the semantic-rebase mount gets
            // no excerpt at all. Its streams are file contents rather than
            // diagnostics, and an excerpt cut from them would put specification
            // text in the session buffer by the one route nobody writes on
            // purpose.
            let stderr_excerpt = if observer.logs_activity {
                protocol::stderr_excerpt(
                    &execution.stderr.bytes,
                    execution.stderr.truncated,
                    &observer.secret_refs(),
                )
            } else {
                None
            };
            logging::log_warn(
                sink,
                &BUFFER,
                &[Domain::Ai, Domain::Backend],
                "agent execution did not complete",
                log_fields! {
                    "vendor" => vendor.as_str(),
                    // The one thing that makes a failed turn findable while it
                    // is still on the machine: `docker logs` is gone with the
                    // container, but the name is what a reader searches their
                    // own shell history and this session's INFO records for.
                    "container" => container_name.as_str(),
                    "outcome" => execution.process_outcome.as_str(),
                    // Why the output was rejected, where that is the reason.
                    // "invalid_structured_output" alone leaves a reader unable
                    // to tell prose from a schema violation from a stream that
                    // was cut short.
                    "reason" => execution.refusal.as_ref().map(EnvelopeInvalid::as_str),
                    // EAC-FR-29 keeps every byte of both streams out of a
                    // record. Their shape is not a byte of them, and it is what
                    // separates the failures a reader would otherwise have to
                    // guess between: a CLI that refused its arguments writes a
                    // line to stderr and nothing to stdout, one that died
                    // mid-answer writes to stdout and stops, and one that never
                    // started writes to neither.
                    "exit_code" => execution.exit_code,
                    "stdout_bytes" => execution.stdout.bytes.len(),
                    "stderr_bytes" => execution.stderr.bytes.len(),
                    "stdout_truncated" => execution.stdout.truncated,
                    "stderr_truncated" => execution.stderr.truncated,
                    // The same number the INFO record above carries, not a
                    // second reading of the clock. Two records a reader lines up
                    // side by side should not disagree about how long one run
                    // took.
                    "duration_ms" => execution.duration_ms,
                    // The sentence the CLI itself wrote about why it stopped.
                    // Everything above narrows a failure down; this is what
                    // names it, and without it a reader has to reproduce the
                    // container by hand to read one line.
                    "stderr_excerpt" => stderr_excerpt,
                },
            );
        }

        execution.duration_ms = started.elapsed().as_millis() as u64;
        Ok(execution)
    }
}
