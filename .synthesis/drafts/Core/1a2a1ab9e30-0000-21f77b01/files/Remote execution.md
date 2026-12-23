## Intent

A user who works in the IDE and does not use Cloud agents for implementation can run implementation runs on remote compute instead of on the local machine. The compute is either an SSH host that the user already has, or a VM that the application provisions at a cloud vendor (Hetzner first) and then reaches over SSH.

The design is hexagonal. A **compute provider** port gives the run a reachable machine and takes it back. The SSH-target adapter provisions nothing. The Hetzner adapter provisions and destroys a VM through the vendor API. After provisioning, one SSH path serves every provider, so a new vendor adds an adapter and changes no run logic. Remote execution is a new place to run the same turns, not a new kind of turn: the graduation loop, the turn result and the way the run reads the change set stay as they are for a local run.

## User journey

- As an author, I add a compute provider in Global settings (an SSH host, or Hetzner with an API token), run a connection test, and see the result.
- As an author, I set one execution target for a project: Local, Remote over SSH, or Remote with a provisioned VM. The setting states what leaves this machine (source code through the git remote, prompts, and the agent credential for the turn) so I know the consequences before the first remote run.
- As an author, I start an implementation run as usual. The run view shows that it is remote, the target, and the phase: provisioning, connecting, preparing the machine, working, reviewing. I see the same live activity, steering and cancel as in a local run.
- As an author, I close the IDE or lose the network and come back. The run rests, then reconnects to the same remote session and continues. I lose no progress of the turn.
- As an author, I see which VMs the application holds, what they cost per hour, and when each one ends. I can destroy one by hand.
- As an author, I cancel a run and the remote process stops. A provisioned VM stays for the stream until the idle timeout, or I destroy it.
- As an author, after a crash I start the application and it lists the VMs that it finds at the vendor with my label and offers to destroy them.

## Requirements

### Target and settings
- A project has exactly one execution target for the whole implementation: Local, Remote SSH, or Remote VM+SSH. There is no per-stage or per-run choice. Local stays the default and local runs do not change.
- Providers live in the user-global registry. The project holds only the choice of target. Vendor API tokens and SSH private keys live in the application secret vault. They never enter `synthesis.toml`, the run checkpoint, logs, events, cloud-init user-data, process arguments, or the agent environment.
- A Hetzner provider holds server type, location and image, with defaults that work. The author sets the idle timeout and the maximum lifetime, with defaults.
- The SSH-target adapter uses an existing host, user and key. The author confirms the host fingerprint once and the application stores it.

### Compute provider port
- The port provides, as a minimum: provision, wait until SSH is ready, status, destroy, and list machines by label. Destroy and list are required for cost safety.
- Every provisioned VM carries a label with the project and the stream.
- Provisioning is idempotent. The VM reference is recorded before the vendor create call is treated as done, so a crash cannot leave a VM that no record names.
- A provisioned VM uses an ephemeral key pair, key-only login, and a host key that the application learns from a trusted channel (injected at provisioning or read from the vendor). Blind accept-on-first-use is not allowed.
- Typed, actionable errors exist for: provisioning failed, quota or capacity, vendor token rejected, SSH unreachable, host key mismatch, machine not ready in time, image missing, and timeout.

### Running a turn
- The turn runs the project's vendor image in Docker on the remote machine, with the same request, arguments and result envelope as a local Docker turn. Microsandbox and the local isolation settings do not apply remotely, and Project settings and Global settings say so. A project whose agent environment is a dev container is out of scope for remote execution and the target setting is not offered for it.
- Code moves through git branch exchange first. The application pushes the exact state of the execution directory to a branch of the project remote. The remote machine clones it, the agent works, and its commits return through the branch. The application then applies them to the execution directory as uncommitted changes, as for every remote agent. Direct transfer over SSH, with no push to the remote, is a later step and is out of scope here. The design must not block it.
- The git credential on the remote machine is scoped to the project and reaches the machine only for the turn. It is never written into a persistent place on the machine.
- The agent vendor credential goes to the machine for the turn only, over SSH, in memory or environment. It is never written to disk on the machine and never to user-data. No extra confirmation is needed at run start. The target settings state this. Codex in `login_folder` mode cannot be used remotely and the application says so when the target is set.
- The turn runs inside tmux on the remote machine, as persistent terminal sessions do locally. A dropped SSH link does not stop the turn: the application reconnects with back-off and reattaches to the same session. The requirement holds also after an application restart.
### Preparing the machine
- The remote machine must hold tmux, git and Docker, and the project's vendor image. Before the first turn the application checks each one. Where something is missing, the run shows the phase "preparing the machine", which part is missing, and what to do.
- For a provisioned VM the application installs tmux, git and Docker over SSH after the first connection, on a stock vendor image, with a fixed and checked procedure. The procedure puts no secret in user-data. The implementer checks which images and features the Hetzner API offers (for example an image with Docker included) and may use them where they give the same result with less time.
- For an SSH host the application installs nothing. It only reports what is missing.
- The vendor image reaches the machine in one of two ways, and the author chooses in the target settings. **Ship** (default): the application sends the local image to the machine over SSH and loads it into Docker there. **Build**: the application builds the project's Dockerfile on the machine from the cloned branch. A third way, pull from a registry, is out of scope. A private registry credential is not needed in either way.
- Image preparation shows progress, can be cancelled, and has bounded time. A failure gives a typed error that names the step: install, ship, build.
- A prepared image stays in the Docker cache of the VM while the VM lives. A later run of the stream reuses it, unless the image reference, the image digest or the Dockerfile changed. Then the application ships or builds it again. A new VM after the idle timeout prepares the image again. A vendor snapshot of a prepared VM is out of scope.
- Ship needs a local image. Where the image is not built on this machine, the run says so and offers the Build way.
- A turn respects the stream queue and its write lock. Live output, steering, permission requests and cancel work as in a container turn. Cancel stops the whole remote process tree.

### VM lifetime and cost
- A provisioned VM serves one stream. Work and review turns, and later runs of that stream, reuse it while it is within the idle timeout.
- The VM is destroyed when: the idle timeout ends, the maximum lifetime ends, the stream is deleted, or the author destroys it. Cancel and failure of a run do not destroy it by themselves; the idle timeout does. Where provisioning or the first connection fails, the VM that was created is destroyed.
- A VM must end its own cost when the application never comes back. The idle timeout and the maximum lifetime run on the VM side as well, based on a heartbeat from the application, and end the billing, not only the power state. Where a vendor cannot do this, the application warns the author at setup.
- At startup the application lists machines that carry its label and have no live record, shows them, and offers to destroy them.
- Before the first provisioning for a provider, the application shows the hourly price and the limits and asks the author to confirm the spend once. A hard maximum run time and a maximum number of machines apply.
- The run view always shows when a VM is up, its hourly cost, and the time left before it ends.

### Run state and reliability
- A failed provisioning, an unreachable host, or a lost link makes the run rest, not fail (per `GXD-FR-XEUX`), until a retry limit ends. The checkpoint holds the machine reference and the tmux session name and no secret.
- Provisioning and image preparation show progress, can be cancelled, and have bounded time.
- No secret appears in any log line, event, error message or UI text. A masked hint is the only secret-derived text.
- The remote run view shows a clear indicator that source code and prompts go to a machine that is not this one.
- SSH works on macOS, Linux and Windows without relying on a system `ssh` binary, or detects it and says what is missing.

### Out of scope
- Other vendors than Hetzner (a stub adapter for tests is enough), GPU, spot pricing, a shared pool of warm machines, VMs shared by several streams or projects, and an interactive terminal on the remote machine.
- Direct code transfer over SSH, Microsandbox remotely, dev container projects, and a cost dashboard.

## Expected deliverables

- The compute provider port, an SSH-target adapter, and a Hetzner adapter.
- A remote turn path that sits behind the existing single turn entry point and returns the same result as a local Docker turn.
- Global settings for providers with a connection test, and a project setting for the one execution target. Both state the consequences of remote execution.
- The run view states: provisioning, connecting, preparing, remote indicator, VM cost and time left, reconnecting.
- VM lifecycle: label, idle timeout, maximum lifetime, VM-side expiry, orphan scan at startup, manual destroy.
- Specifications updated for the new behaviour.

## Definition of done

- A run on a plain SSH host completes and gives the same change set and result as a local run.
- A run on a fresh Hetzner VM completes, with Docker, tmux, git and the vendor image prepared by the application, in both the Ship and the Build way. The next run of the same stream reuses the VM and the image with no new transfer. A changed Dockerfile makes the next run prepare the image again. After the idle timeout the VM is gone at the vendor.
- After a forced kill of the application, the VM reaches its end of life without the application, and the orphan scan shows any VM that is left at the next start.
- After the SSH link drops during a turn, and after an application restart during a turn, the run reconnects to the same tmux session and completes.
- Cancel stops the remote process. A failed provisioning leaves no VM.
- A second, fake provider is added with no change to the SSH execution path or the run logic.
- A search of logs, events, checkpoints, user-data and process arguments of a remote run finds no secret.
- Local runs behave as before.