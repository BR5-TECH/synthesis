//! What one turn hands its container, whatever the place it runs in: the mounts,
//! the environment, the served tools, and the launch files.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::docker_in_docker::DockerInDockerAdditions;
use super::place::Place;
use super::served::Served;
use super::*;

/// What a launch knows before it composes anything.
pub(super) struct Basis<'a> {
    pub cli: &'static dyn cli_agents::CliAgent,
    pub vendor: &'a str,
    /// The canonical execution directory, and its spelling as a mount source.
    pub directory: &'a Path,
    pub mount_source: &'a str,
}

pub(super) struct Composition {
    /// EAC-FR-ZKMR: the container names the host path of the directory.
    pub aligned: bool,
    /// Where the CLI sees the execution directory.
    pub workspace: String,
    /// The execution directory is the first one.
    pub mounts: Vec<BindMount>,
    pub env_names: Vec<String>,
    pub env: BTreeMap<String, SecretString>,
    pub masked_env: BTreeSet<String>,
    pub env_literals: Vec<(String, String)>,
    pub masked_paths: Vec<String>,
    pub session_state_dir: Option<PathBuf>,
    pub launch_files_dir: Option<PathBuf>,
    pub argv_files: Vec<cli_agents::LaunchFile>,
    pub served: Option<Served>,
    pub milestone_reminder: bool,
    /// EAC-FR-41: the turn sees no repository metadata.
    pub masked: bool,
    /// The groups, the hosts, and the socket. Its mounts and its variables are
    /// in the lists above.
    pub dind: DockerInDockerAdditions,
}

impl AgentCliExecutor {
    pub(super) fn compose_turn<S>(
        &self,
        sink: &S,
        context: &LaunchContext<'_>,
        request: &AgentExecutionRequest,
        basis: &Basis<'_>,
        place: &Place<'_>,
        credential: AgentLaunchCredential,
    ) -> Result<Composition, AgentExecutionError>
    where
        S: LogSink + Clone + Send + Sync + 'static,
    {
        let abilities = basis.cli.abilities();
        // EAC-FR-ZKMR: the execution directory alone decides the shape. Where
        // its host path is one a container can be given, the container names it
        // and the application and the turn inside name one string for one file;
        // where it is not, the launch takes the fallback shape and the directory
        // stands at the fixed path.
        let aligned = descriptor::container_path(basis.directory);
        let workspace = aligned.clone().unwrap_or_else(|| WORKSPACE_TARGET.to_string());
        let mut mounts = vec![BindMount {
            source: basis.mount_source.to_string(),
            target: workspace.clone(),
            read_only: false,
        }];
        // EAC-FR-15 / EAC-FR-16 / EAC-FR-QHIU: what the credential gives the
        // container, composed as an interactive terminal composes it.
        // AIC-FR-ISOC: `masked_env` holds the variables whose values a record
        // may not carry. EAC-FR-29 bars a credential's location from a record
        // as firmly as it bars a token, so `masked_paths` keeps a credential
        // mount's paths, to be masked out of a stderr excerpt.
        let session_state = basis
            .cli
            .session_state(matches!(credential.material, agentic::LaunchMaterial::Mount { .. }));
        let credential::CredentialParts {
            mut env_names,
            mut env,
            mut masked_env,
            mounts: credential_mounts,
            mut env_literals,
            masked_paths,
        } = credential::credential_parts(basis.cli, credential)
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
            self.session_state_for(context.fs, basis.vendor, session_state, context.project_key)?
        {
            let source = descriptor::mount_source(&host_dir).ok_or(
                AgentExecutionError::ExecutionDirectoryInvalid(DirectoryProblem::Unmountable),
            )?;
            mounts.push(BindMount { source, target: target.to_string(), read_only: false });
            env_literals.push((env_name.to_string(), target.to_string()));
            session_state_dir = Some(host_dir);
        }

        // --- 5a. EAC-FR-HRTK: the served tools; EAC-FR-BOXF: launch files --
        //
        // EAC-FR-QOWE: the grant comes before any container or process. It
        // ends when `served` is dropped at the end of the call (EAC-FR-ZCNC).
        // IMA-FR-DVMR: a CLI that attaches no MCP tools gets none.
        let served = abilities
            .served_tools
            .then(|| {
                super::served::attach(
                    sink,
                    request,
                    basis.cli.longest_served_call(),
                    &mut env_names,
                    &mut env,
                    &mut masked_env,
                )
            })
            .flatten();
        // EAC-FR-WBIF: a launch with the served tools whose instruction holds
        // the milestone block carries the vendor's reminder.
        let milestone_reminder = abilities.milestone_reminder
            && served.is_some()
            && milestone::instruction_holds_block(&request.task.instruction);
        let argv_files = basis.cli.launch_files();
        let mut launch_files_dir: Option<PathBuf> = None;
        if !argv_files.is_empty() {
            let dir = self.launch_files_dir(context.fs, &argv_files)?;
            let source = descriptor::mount_source(&dir).ok_or_else(|| {
                AgentExecutionError::LaunchFailed("launch files: unmountable path".to_string())
            })?;
            mounts.push(BindMount {
                source,
                target: cli_agents::LAUNCH_FILES_TARGET.to_string(),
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
                basis.mount_source,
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
        // A launch rule, because the mount set alone does not hide a repository
        // (a linked worktree, metadata inside the tree, a nested checkout). It is
        // keyed on either condition, and masking wins over the read-only access
        // below wherever both would apply.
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
        // REX-FR-DIRT: a remote machine has the clone with its own metadata.
        if !masked && !matches!(place, Place::Remote) {
            let granted = if place.is_micro_vm() {
                // EAC-FR-TMQS: the store as a generated directory.
                self.sandbox_repository_mounts(
                    sink,
                    context.fs,
                    basis.directory,
                    &workspace,
                    aligned.is_some(),
                )
            } else {
                self.repository_mounts(context.fs, basis.directory, &workspace, aligned.is_some())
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
                            "sandboxed" => place.is_micro_vm(),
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
        let vm_daemon = place.is_micro_vm()
            && crate::isolation::runs_docker_daemon(
                dind_settings.enabled,
                dind_settings.under_microsandbox,
            );
        // EAC-FR-GOAR: a dev container gets Docker from its own config only.
        let local_only = matches!(place, Place::Docker);
        let mut dind = if masked || !local_only {
            docker_in_docker::DockerInDockerAdditions::default()
        } else {
            docker_in_docker::additions(&context.docker_in_docker)?
        };
        if context.docker_in_docker.enabled && !masked && local_only {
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
        mounts.append(&mut dind.mounts);
        env_literals.append(&mut dind.env_literals);
        // EAC-FR-WQNH: a long check runs to its end, whatever the image and the project set.
        env_literals.extend(basis.cli.extra_environment(&env_names));
        if vm_daemon {
            env_literals.push((
                descriptor::DOCKER_HOST_ENV.to_string(),
                descriptor::VM_DOCKER_HOST_VALUE.to_string(),
            ));
        }

        Ok(Composition {
            aligned: aligned.is_some(),
            workspace,
            mounts,
            env_names,
            env,
            masked_env,
            env_literals,
            masked_paths,
            session_state_dir,
            launch_files_dir,
            argv_files,
            served,
            milestone_reminder,
            masked,
            dind,
        })
    }
}
