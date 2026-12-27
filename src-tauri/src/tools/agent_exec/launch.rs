//! The launch itself: one call to `execute_agent_cli` from the point the task
//! document is read to the point a normalized result is returned.
//!
//! Split out of `agent_exec.rs` for size alone. Everything here is a method of
//! [`AgentCliExecutor`] and reads the module's own private items through
//! `super`.

use std::time::Instant;

use super::compose_turn::{Basis, Composition};
use super::final_event::FinalEventRule;
use super::launch_outcome::{
    cancelled_before_launch, note_resume, read_usage, resume_refusal, resume_unavailable,
    stamp_session,
};
use super::place::{Place, PlaceRun};
use super::remote;
use super::vendor_report::VendorReport;
use super::*;
use crate::implementation_agents::execution_directory;

impl AgentCliExecutor {
    pub(super) async fn launch<S>(
        &self,
        sink: &S,
        context: &LaunchContext<'_>,
        selection: &adapter::CliSelection,
        request: AgentExecutionRequest,
        started: Instant,
    ) -> Result<AgentExecution, AgentExecutionError>
    where
        S: LogSink + Clone + Send + Sync + 'static,
    {
        // --- 1. The task document, before anything external is touched ------
        request.task.validate().map_err(AgentExecutionError::TaskInvalid)?;
        let mut stdin_bytes =
            request.task.to_stdin_bytes().map_err(AgentExecutionError::RequestTooLarge)?;

        // --- 2. The CLI that the dispatch resolved (EAC-FR-03) ---------------
        let adapter::CliSelection { vendor, model_id, effort_id } = selection.clone();
        let cli = cli_agents::cli_agent(&vendor)
            .ok_or_else(|| AgentExecutionError::UnsupportedIntegration(vendor.clone()))?;
        let abilities = cli.abilities();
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
            let supported = cli.effort_supported(effort);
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
        if let Some(refused) =
            resume_refusal(sink, &request, &vendor, abilities.resume, resume_session, started)
        {
            return Ok(refused);
        }

        // --- 4. The execution directory -------------------------------------
        let execution_directory = execution_directory(context.fs, &request.execution_directory)
            .map_err(AgentExecutionError::ExecutionDirectoryInvalid)?;
        let mount_source = descriptor::mount_source(&execution_directory)
            .ok_or(AgentExecutionError::ExecutionDirectoryInvalid(DirectoryProblem::Unmountable))?;

        // Decided before anything is mounted, because the mount set differs
        // (EAC-FR-BJLI).
        let place = self.place_of(context, &request, devcontainer)?;

        // --- 5. Launch material, from AIC and nowhere else -------------------
        let credential =
            agentic::resolve_agent_launch_credential(context.store, context.integrations, &vendor)
                .map_err(AgentExecutionError::CredentialUnavailable)?;

        // EAC-FR-IGXZ: a session that a CLI made under another credential mode
        // can be out of its reach, so the resume is refused here, before any
        // container exists.
        let credential_mode = credential.mode.clone();
        let continuation =
            request.task.resume.as_ref().and_then(|r| r.continuation_token.as_deref());
        let conflict = resume_session
            .and_then(|_| cli.resume_conflict(continuation, credential_mode.as_deref()));
        if let Some(conflict) = conflict {
            logging::log_warn(
                sink,
                &BUFFER,
                &[Domain::Ai, Domain::Backend],
                "agent session resumption unavailable after an authentication mode change",
                log_fields! {
                    "vendor" => vendor.as_str(),
                    "recorded_mode" => conflict.recorded,
                    "current_mode" => conflict.current,
                },
            );
            return Ok(resume_unavailable(started));
        }

        if matches!(place, Place::Remote) {
            let local = cli.local_credential(credential_mode.as_deref());
            remote::refuse(devcontainer.is_some(), local)?;
        }

        // --- 5a. What the container gets ------------------------------------
        let basis = Basis {
            cli,
            vendor: &vendor,
            directory: &execution_directory,
            mount_source: &mount_source,
        };
        let Composition {
            aligned,
            workspace,
            mounts,
            mut env_names,
            mut env,
            mut masked_env,
            mut env_literals,
            masked_paths,
            session_state_dir,
            launch_files_dir,
            argv_files,
            served,
            milestone_reminder,
            masked,
            mut dind,
        } = self.compose_turn(sink, context, &request, &basis, &place, credential)?;

        // EAC-FR-ALXY: how this CLI calls the served tools, which only it knows.
        let mut instruction = request.task.instruction.clone();
        if let Some(text) = cli.served_tools_text().filter(|_| served.is_some()) {
            instruction = format!("{instruction}\n\n{text}");
            let task =
                AgentTaskRequest { instruction: instruction.clone(), ..request.task.clone() };
            task.validate().map_err(AgentExecutionError::TaskInvalid)?;
            stdin_bytes = task.to_stdin_bytes().map_err(AgentExecutionError::RequestTooLarge)?;
        }

        // --- 6. The runtime --------------------------------------------------
        //
        // EAC-FR-SNMS: only a launch in Docker reaches a Docker runtime here.
        let runtime = match place {
            Place::Docker => {
                let ready =
                    self.docker_ready(sink, context, &vendor, &image, &request.cancellation);
                let Some(runtime) = ready.await? else {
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
                };
                Some(runtime)
            }
            _ => None,
        };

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

        // EAC-FR-BRBW: the build folders on their volumes, made ready now that
        // the image is present.
        let mut volumes = Vec::new();
        if !masked && build_folders::uses_build_folders(request.turn_kind) {
            match &runtime {
                Some(runtime) => {
                    volumes = build_folders::volumes_for(
                        sink,
                        runtime.as_ref(),
                        build_folders::BuildFolderLaunch {
                            fs: context.fs,
                            image: &image,
                            checkout: &execution_directory,
                            workspace: &workspace,
                            folders: context.build_folders,
                            cancel: request.cancellation.clone(),
                        },
                    )
                    .await;
                }
                None => build_folders::note_unused(sink, context.build_folders),
            }
        }

        // EAC-FR-21: a vendor that lets the executor name the session is given
        // one before it runs, so the turn's identity is known rather than
        // recovered afterwards. A vendor that only reports its own gets none,
        // and the value below is never placed in its vector.
        let assigned_session_id = descriptor::new_session_id();

        // EAC-FR-RMTG: the machine, ready for this turn, or the session of it
        // that is not read.
        let opening = remote::Opening {
            vendor: &vendor,
            image: &image,
            execution_directory: &execution_directory,
            exchange: request.exchange.as_ref(),
            launch_files: &argv_files,
            resume: resume_session.is_some(),
            cancel: request.cancellation.clone(),
        };
        let opened = match remote::open_turn(self.remote.as_ref(), sink, opening).await {
            // REX-FR-DKBT: a cancel is not a failure of the machine.
            Err(error) if remote::is_cancel(&error) => return Ok(cancelled_before_launch(started)),
            opened => opened?,
        };
        let mut remote_turn = match opened {
            remote::Opened::Local => None,
            remote::Opened::Turn(turn) => Some(turn),
            remote::Opened::ResumeUnavailable => return Ok(resume_unavailable(started)),
        };

        // EAC-FR-PSOV / EAC-FR-GPVY: the endpoint URL of the runtime, and the
        // host mapping a Docker launch on Linux needs for it.
        let served_url = match (remote_turn.as_mut(), served.as_ref()) {
            (Some(turn), Some(served)) => match turn.served_url(served.port).await {
                Err(error) if remote::is_cancel(&error) => {
                    return Ok(cancelled_before_launch(started))
                }
                url => Some(url?),
            },
            _ => served.as_ref().map(|served| {
                served.wire(
                    place.is_micro_vm(),
                    matches!(place, Place::DevContainer(_)),
                    &mut dind.extra_hosts,
                )
            }),
        };
        let argv_request = cli_agents::ArgvRequest {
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
            served_tools_url: served_url.as_deref(),
            served_tools_digest: served.as_ref().map(|served| served.digest.as_str()),
            // EAC-FR-QFQT: the question wait plus 120 seconds, where the
            // launch attaches the author tools.
            served_tool_timeout_ms: served.as_ref().and_then(super::served::Served::tool_timeout),
        };
        let vendor_args = cli.argv(&argv_request);
        // EAC-FR-YNDX: what the CLI takes from its environment alone.
        env_literals.extend(cli.request_environment(&argv_request));
        // EAC-FR-DMFI: the report stays on a remote machine.
        let vendor_report = session_state_dir
            .as_deref()
            .filter(|_| !matches!(place, Place::Remote))
            .zip(cli.report_file(&argv_request))
            .map(|(state, file)| VendorReport { vendor: &vendor, path: state.join(file) });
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
        let mut container = descriptor::ContainerSpec {
            name: container_name.clone(),
            image: image.clone(),
            host_uid,
            host_gid,
            workdir: workspace.clone(),
            mounts,
            volumes,
            groups: dind.groups,
            extra_hosts: dind.extra_hosts,
            env_names: env_names.clone(),
            env_literals,
            vendor_args,
            entrypoint: None,
            network: descriptor::NETWORK,
        };
        if let Some(turn) = &remote_turn {
            let local = [session_state_dir.as_deref(), launch_files_dir.as_deref()];
            turn.place(&vendor, &mut container, &mount_source, local)?;
        }
        let (program, argv) = place.invocation(&container);

        // EAC-FR-29: everything this launch handed the container that a record
        // may not carry — the secrets in its environment, the credential paths
        // that are a credential's location rather than its value, and the
        // session identities. Assembled once and used by every masked thing
        // below it, so the observer and the failure excerpt cannot come to
        // disagree about what a record may say.
        let secrets = protocol::with_json_spellings(
            env.iter()
                .filter(|(name, _)| masked_env.contains(name.as_str()))
                .map(|(_, value)| value.expose().to_string())
                .chain(masked_paths.iter().cloned())
                .chain(std::iter::once(assigned_session_id.clone()))
                .chain(resume_session.map(str::to_string)),
        );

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
                "paths_aligned" => aligned,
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
                "isolation" => if place.is_micro_vm() { "microsandbox" } else { "none" },
                // EAC-FR-BOXF: how many fixed files the vector names. A count,
                // never their text.
                "launch_files" => argv_files.len(),
                // EAC-FR-IGXZ: which credential mode the turn runs under. A
                // mode name, never the credential.
                "auth_mode" => credential_mode.clone(),
            },
        );

        // EAC-FR-CPEP: the run is cancelled through a token linked to the
        // caller's, so a durable failure never sets the caller's own flag.
        let run_cancel = request.cancellation.linked();
        let observer = LaunchObserver {
            cli,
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
            milestones: served.as_ref().map(|served| served.tools.clone()),
            vendor: vendor.clone(),
            container: container_name.clone(),
            turn: crate::notes::new_note_id(),
            workspace: Some(workspace.clone()),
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
        observer.emit_invocation_and_task(
            &format!("{program} "),
            &argv.join(" "),
            &stdin_bytes,
            &instruction,
        );

        // EAC-FR-HZIE / EAC-FR-QHAY: the vendor's final event, where it declares
        // one.
        let final_event = FinalEventRule::for_vendor(cli.final_event());
        // EAC-FR-MSFR: a launch with an author desk runs under the turn clock,
        // which does not count the time its calls waited for the author.
        let limit = Duration::from_millis(request.task.execution.timeout_ms);
        let turn_clock =
            super::turn_clock::TurnClock::new(served.as_ref().and_then(|s| s.clock()), limit);
        // The identity is asserted back only where the executor supplied it: on
        // a resumed turn the session is the vendor's own, and there is nothing
        // of ours for it to have to match.
        // REX-FR-REAT: a session that is read again was started with the
        // identity of the launch that started it.
        let expected_session_id = match &remote_turn {
            Some(turn) if turn.attached() => turn.expected_session_id(),
            _ => (abilities.assigns_session && resume_session.is_none())
                .then(|| assigned_session_id.clone()),
        };
        let attached = remote_turn.as_ref().is_some_and(|turn| turn.attached());
        let run = PlaceRun {
            vendor: &vendor,
            turn_kind: request.turn_kind,
            scope: request.sandbox_scope.as_ref(),
            container: &container,
            argv: &argv,
            env: &env,
            stdin: &stdin_bytes,
            limit,
            clock: &turn_clock,
            cancel: run_cancel,
            observer: &observer,
            final_event,
            expected_session_id: expected_session_id.clone(),
            aligned,
            served_port: served.as_ref().map(|served| served.port),
        };
        let ran = self.run_in_place(
            sink,
            context,
            &place,
            runtime.as_ref(),
            remote_turn.as_deref_mut(),
            run,
        );
        let ran = ran.await;
        // EAC-FR-ISRB / EAC-FR-DMFI: read where the process ended, and deleted
        // before any path out.
        let report = vendor_report.as_ref().and_then(|report| {
            let text = ran.is_ok().then(|| report.read(sink, context.fs)).flatten();
            report.delete(sink, context.fs);
            text
        });
        let (mut outcome, container_removed) = match ran {
            Err(error) if remote::is_cancel(&error) => return Ok(cancelled_before_launch(started)),
            ran => ran?,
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
        // EAC-FR-MSFR: a run the turn clock ended timed out.
        outcome.end = turn_clock.end_of(outcome.end, request.cancellation.is_cancelled());
        let ended_after_final_event = outcome.end == RunEnd::EndedAfterFinalEvent;
        let mut execution = self.interpret(
            cli,
            outcome,
            started,
            container_removed,
            expected_session_id.as_deref(),
            request.task.result_contract,
        );
        read_usage(cli, &mut execution, report.as_deref());
        // EAC-FR-KBVA: a failed run, and a run that exited non-zero, carry
        // what the vendor said about it, masked as every other path out of
        // this tool is (EAC-FR-29). A semantic-rebase execution gives no
        // stream excerpt anywhere (EAC-FR-42), so it carries none.
        let failed_run = execution.refusal == Some(EnvelopeInvalid::VendorRunFailed)
            || execution.process_outcome == ProcessOutcome::NonZeroExit;
        if failed_run && observer.logs_activity {
            let stdout = execution.stdout.as_utf8().unwrap_or_default();
            let stderr = String::from_utf8_lossy(&execution.stderr.bytes);
            execution.vendor_failure =
                cli.reported_failure(stdout, &stderr, report.as_deref()).and_then(|message| {
                    protocol::vendor_failure_line(&message, &observer.secret_refs())
                });
        }
        stamp_session(&mut execution, &vendor, credential_mode.as_deref());
        if ended_after_final_event {
            super::finish::warn_stopped_after_answer(sink, &vendor, &container_name);
        }

        // A session that was attached to is not a resume of another one.
        let asked = resume_session.filter(|_| !attached);
        note_resume(sink, &mut execution, &vendor, asked);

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
        // REX-FR-PUSH: the changes come back before the turn is finished.
        let turn = remote_turn.as_mut();
        match remote::finish_turn(turn, sink, &request, &execution_directory, &execution).await {
            // The session record stays, so a later turn brings the result back.
            Err(error) if remote::is_cancel(&error) => {
                let session = execution.session.take();
                execution = AgentExecution { session, ..cancelled_before_launch(started) };
            }
            brought => brought?,
        }

        // EAC-FR-THUT: the run's own channel says how the run ended, so a
        // watched turn that was stopped does not just end mid-command. The
        // line holds counts and codes alone, so it needs no mask.
        // EAC-FR-RGWY: every milestone of the launch goes before `finished`.
        observer.deliver_milestones();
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
            super::finish::warn_incomplete(
                sink,
                &observer,
                vendor.as_str(),
                &container_name,
                &execution,
            );
        }

        execution.duration_ms = started.elapsed().as_millis() as u64;
        Ok(execution)
    }
}
