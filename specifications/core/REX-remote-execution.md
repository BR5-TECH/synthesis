# Remote execution

**Spec code:** `REX`
**HLD:** GR-3, GR-8

## Intent
Remote execution is a new place to run the turns of an implementation run, not a new kind of turn. An author who works in the IDE sends the turns to an SSH host or to a provisioned VM (per `CPV-compute-providers.md`), which are executors of the pool of the project (per `EXP-executor-pool.md`). The graduation loop, the turn result, and the way the run reads the change set stay as they are for a local run. Out of scope: direct code transfer over SSH, Microsandbox on the remote machine, dev container projects, a registry pull, and an interactive remote terminal.

## Functional requirements

### Target
1. **REX-FR-TRGT** The execution target of a turn is the kind of the executor of its run (per `EXP-executor-pool.md` EXP-FR-KEEP): `local` for `this_machine`, `remote_ssh`, or `remote_vm`. All the turns of a run have the executor of the run. There is no choice for one stage. The size of a provisioned VM can be a choice of the project (per `MSZ-machine-size.md` MSZ-FR-UGBM).
2. **REX-FR-STOR** The pool of executors and the image way are in the project-local store (per `EXP-executor-pool.md` EXP-FR-STOR), and not in the committed store.
3. **REX-FR-LOCL** A run whose execution target is `local` runs its turns as it did without this feature.
4. **REX-FR-REFU** `save_executor_pool` refuses a pool that holds a provider for a dev container project with `devcontainer_unsupported`, and for Codex in `login_folder` mode with `codex_login_folder`. A launch on a provider refuses the same two cases.
5. **REX-FR-KIND** The target applies to each CLI turn of an implementation run. A protocol backend keeps its own transport. A `semantic_rebase` turn and a PR summary run run on this machine.
6. **REX-FR-ENTR** A remote turn goes through `execute_agent_cli` with the same request, vendor arguments, task document, and result envelope as a local Docker turn. Microsandbox, Docker-in-Docker, and build folder settings do not apply.

### Machine preparation
7. **REX-FR-TOOL** Before a turn the application checks that the machine has `tmux`, `git`, `docker`, `tar`, `timeout`, `pkill`, `base64`, and `sha256sum`, and that the SSH user can use Docker.
8. **REX-FR-INST** In the setup of a provisioned VM (per `CPV-compute-providers.md` CPV-FR-JHUQ) the application installs the missing tools, the CA certificates, and, where the distribution has a package of it, the Docker `buildx` plugin with one fixed procedure, and checks them again. It tries the package commands 3 times. Before each turn it installs what is missing. The procedure holds no secret.
9. **REX-FR-NOIN** On an `ssh` host the application installs nothing without an act of the author. A missing tool fails the turn with `tool_missing`, which names each missing tool and what to do.
9. **REX-FR-QMXA** On an act of the author the application installs the missing tools on an `ssh` host with the procedure of REX-FR-INST, as `root` or with `sudo`. It starts Docker and adds the user to the `docker` group. It is possible only where the host has `apt-get`. Otherwise the answer is a command for the author.
9. **REX-FR-HWBP** Where `sudo` on the host asks for a password, the author can enter it for one installation. The application sends it on the standard input of `sudo`, over the SSH connection, and uses no password that `sudo` remembers. It is in no argument, file, record, log, or event, and the application forgets it when the installation ends.
9. **REX-FR-YCNV** A password that `sudo` refuses changes nothing on the host and fails with `sudo_password_refused`. One entry gives one try. A user who is not permitted to use `sudo` fails with `sudo_not_permitted`, whose sentence names the command as the way on.
9. **REX-FR-TWCI** Before the act, the surface names what is installed, and says that a member of the `docker` group has the rights of an administrator of the host. After it, the application connects again, because a session keeps its old groups, and checks each tool again.
10. **REX-FR-ZRCG** The image way `auto` is the default. It is `build` where the image has a Dockerfile that the machine can build from the cloned branch, and `ship` where it has none. The start of a run needs Docker on this computer only where no executor of the pool is a provider that uses `build`.
11. **REX-FR-SHIP** With the image way `ship`, the application sends the local image to the machine over SSH and loads it into Docker there.
12. **REX-FR-LOCI** Where the image is not on this machine, a `ship` preparation fails with `image_missing`, and its sentence offers the `build` way.
13. **REX-FR-ARCH** Where the architecture of the local image differs from that of the machine, a `ship` preparation fails with `image_architecture`. Its sentence offers the `build` way and, for a provisioned VM, a server type of the architecture of the image.
14. **REX-FR-BULD** With the image way `build`, the application builds the Dockerfile of the project on the machine from the cloned branch. It uses BuildKit where the machine has the Docker `buildx` plugin, and the classic builder where it does not. An image with no Dockerfile fails with `image_missing`.
15. **REX-FR-CACH** A prepared image is used again while the machine holds it, with no new transfer. The application prepares it again when the image reference, the local image id, or the Dockerfile changes.
16. **REX-FR-BNDS** Each preparation step reports progress, stops on cancel, and has a time limit. A failure has the code `image_prepare_failed` and names the step: `install`, `ship`, or `build`.
17. **REX-FR-SAKF** A cancel or a time limit of an install, a clone, an image load, an image build, or a push ends that command and its processes on the machine. The machine applies the same time limit itself, also with no application connected.
18. **REX-FR-SXUK** The sentence of a failed install, load, build, or push gives the last lines of its error output, with secrets masked, and shows on the run. The log record of the failure holds the step, the machine id, and the exit status, and no output. An install and a build report the elapsed time while they run.
19. **REX-FR-SKRK** Before it takes a machine for a new turn session, the application checks what needs only this computer: the git remote and its token, the local image for `ship`, its architecture where the provider record holds that of the machine, and the Dockerfile for `build`. A refusal creates no VM. A turn that attaches to a session on a held machine needs no such check.

### Code and credentials
20. **REX-FR-EXCH** Before a turn the application pushes the snapshot of the execution directory to the exchange branch of the run (per `GBX-git-branch-exchange.md`). The machine clones that branch.
21. **REX-FR-NIYX** Where a turn needs a new VM and its run has no session record, the application pushes the snapshot while the VM starts. A provisioning that fails or is cancelled leaves the exchange branch to the run.
22. **REX-FR-MRCX** With the image way `ship`, the application sends the image while the machine clones the branch. Where one of the two fails, the other one ends.
23. **REX-FR-DIRT** On the machine, HEAD is the HEAD of the execution directory and the other changes of the snapshot are not committed, as in a local turn.
24. **REX-FR-PUSH** After the agent process ends, the machine commits the working tree as one child of the snapshot and pushes it to the exchange branch. The application applies it to the execution directory as uncommitted changes, one time for each session. Where the change set cannot apply, the application drops the session and says so on the run, and the commit stays on the exchange branch until the next snapshot of the run.
25. **REX-FR-UHPR** The edits of a turn that did not complete come back in the same way, as the edits of a local turn stay in the execution directory. This is so after a failed or invalid answer, a non-zero exit, a passed time limit, a cancel, and a session that stopped with no result. The application first ends the processes of the session, then brings the edits back, then drops the session. The turn keeps its own outcome. A cancel can come while the application connects to a session of the turn that it is not attached to; the application then stops that session, and the next turn of the run brings its edits back (REX-FR-PVYF). An application exit brings nothing back (REX-FR-QUIT). A turn whose kind changes no file brings back only its run folders.
26. **REX-FR-PVYF** Where the edits of a session do not come back, the application keeps the session record, and the run says that the edits are still on the machine. The next turn of the run brings them back before it starts a session. Where that fails, the turn does not start, and its sentence says why. After two such turns, the sentence says that Continue runs the turn without those edits, and the next turn does so. The author can discard the run instead.
27. **REX-FR-UREN** Where the VM that holds the edits of a run is destroyed or gone before they came back, the next turn of the run fails one time with `machine_destroyed`. Its sentence says that those edits are lost and that Continue runs the turn again on a new VM. The author continues the run or discards it.
28. **REX-FR-CJSE** Where the run moved to another executor, the next turn brings the edits of an earlier session back from the machine of that session. Where that machine does not answer, the turn fails one time and says so. The next turn of the run starts without those edits, and the application ends that session when the machine answers.
29. **REX-FR-SIDE** The check folder and the scratch folder of the run are not in the exchange. The application copies them to the machine before the turn and from the machine after it, over SSH. A file that the application copied to the machine and that is not there after the turn is removed on this computer too. Only the turn that made them brings them, or a later turn that attaches to its session. Where they do not come back after a turn that did not complete, the run says so.
30. **REX-FR-GTOK** The git credential is the GitHub token of the project. It reaches the machine for the turn only, over SSH, and is never written to a file there. The agent container does not get it. The git commands of the application on the machine use a git folder that no container mounts, so no hook or setting of the agent runs with the credential. The agent gets a copy of that folder.
31. **REX-FR-ACRD** The agent credential reaches the container through the standard input of the launch. It is never in an argument, in the Docker configuration of the container, in user-data, or in a file on the machine.
32. **REX-FR-NLOG** The container uses no Docker log driver.

### Turn session
33. **REX-FR-TMUX** The agent container runs in a `tmux` session on the machine. A lost SSH link does not stop the turn.
34. **REX-FR-RCON** After a lost link the application connects again with back-off and continues to read the same session. After 10 minutes with no connection the turn fails with `ssh_unreachable`, the session stays, and the run waits for its executor (per `EXP-executor-pool.md` EXP-FR-BACK). Where the host still asks for an approval after that time, the code is `ssh_needs_approval` (per `CPV-compute-providers.md` CPV-FR-SBLD), the session stays, and the run rests (per `EXP-executor-pool.md` EXP-FR-STAY). Where the VM of the session is destroyed, or the vendor no longer holds it, the turn fails at once with `machine_destroyed`, and its sentence says that Continue starts the turn again on a new VM.
35. **REX-FR-REAT** The application records the session, with a name that no other session has, before it starts it. A later turn of the same run and part attaches to a session on the same machine that runs, or that ended and is not read, and starts no second one. A session that a cancel or a time limit stopped is not attached to. This is so also for a cancel by the author while the result comes back: the next turn brings the edits back and starts a new session.
36. **REX-FR-QUIT** An application exit detaches from the session and stops nothing on the machine.
37. **REX-FR-KILL** A cancel of the turn kills every process of the `tmux` session and removes the container. The turn folder is removed after the edits are back. Where the machine does not answer, the application keeps the record, tries again, and never attaches to that session. A run that ends removes the turn folder of each of its sessions and brings nothing back.
38. **REX-FR-TIME** The machine stops a turn that passes its time limit, also with no application connected. A turn that can wait for the author gets at most 4 hours more.
39. **REX-FR-LIVE** Live output reaches the run while the turn runs. After a new connection, no line that the run already holds is delivered again.
40. **REX-FR-SERV** The served tools of a turn reach the machine through a reverse SSH tunnel. A container of such a turn uses the host network of the machine. After an application restart the served tools of a turn that runs do not answer.
41. **REX-FR-SESS** The vendor session directory stays on the machine for the stream. A resume on a machine that does not hold the session reports `resume_unavailable`.
42. **REX-FR-LKAA** When a stream ends, the application removes the folder of the stream on each `ssh` host that ran a turn of it. A run that is not in a stream has its folder removed when the run ends. Where the host does not answer, the application keeps a record of the removal and tries again.
43. **REX-FR-AKLY** On the machine, the folder `~/.synthesis` is readable only by the SSH user.

### Run state
44. **REX-FR-REST** A failed provisioning, an unreachable host, or a lost link makes the run rest and not fail (per `GXD-graduation-execution.md` GXD-FR-XEUX). A transient provisioning failure is tried 3 times first. `EXP-executor-pool.md` EXP-FR-NEXT and EXP-FR-BACK say when the run continues by itself.
45. **REX-FR-DKBT** A cancel of a remote turn in any step, also while the machine is provisioned or prepared or while the result comes back, gives a cancelled execution and not a failure of the machine. The run keeps the reason of the cancel. After an application exit the session record stays.
46. **REX-FR-AUTO** After an application start, a run that the exit or a crash stopped, and that has a session that is not read, continues with no action of the author.
47. **REX-FR-CKPT** The run checkpoint holds the machine id and the `tmux` session name of a remote turn, and no secret.
48. **REX-FR-VIEW** A run with a remote target carries a `remote` object: the target, the provider label, the phase, a detail sentence, and the machine. It holds no secret. The hourly price and the end time of a VM come from the machine list of `CPV-compute-providers.md`, which stays correct after the turn ends.
49. **REX-FR-PHAS** The phase is `provisioning`, `connecting`, `preparing`, `working`, `reviewing`, `reconnecting`, or `idle`. Each change announces the run.
50. **REX-FR-LOGS** Each remote step writes a log record with the step, the machine id, and the outcome code. No record holds a secret or user content.

## Contract surface

The `remote` object of a graduation run holds `target`, `providerLabel`, `phase`, `detail`, and `machineId`.
