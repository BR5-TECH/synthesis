# Development

This document is the reference for the commands that build, test, and check the
repository. The project overview is in the root [`README.md`](../README.md). The
architecture is in [`docs/README.md`](README.md).

A specification owns the meaning of every command below. This document states
the command and where it runs, and names the specification that owns it.

## Tasks

Every command a person or an agent runs by hand is named in the repository's
only task file, [`Taskfile.yaml`](../Taskfile.yaml), at the repository root.
Specification:
[`specifications/infra/TSK-taskfile.md`](../specifications/infra/TSK-taskfile.md).

Install the [Task](https://taskfile.dev) runner, then run `task --list` to see
the nineteen tasks:

```bash
task build            # bundle the desktop application for this host
task build:macos      # bundle it on a macOS host
task build:linux      # bundle it on a Linux host
task build:windows    # bundle it on a Windows host
task build:host       # build the environment service for this host
task build:host:linux # build the environment service for Linux, in Docker
task docker           # build every container image locally, under one tag
task lint             # check the format and the Clippy lints of every Rust crate
task lint:backend     # check the application crate alone
task lint:mock        # check the agentic CLI mock crate alone
task lint:server      # check the server crate alone
task lint:host        # check the environment service crate alone
task specs            # check the specification corpus for broken references
task tests            # run every verification lane the pipeline runs
task tests:backend    # run the application backend lane alone
task uat:dind         # run the Docker-in-Docker acceptance test on this machine
task uat:environment  # check a remote environment on a real host in Docker
task uat:openspec     # run the OpenSpec acceptance tests against the real CLI
task uat:openspec-image # check that the agent image holds a usable OpenSpec CLI
task uat:mistral-vibe  # run the real Mistral Vibe CLI against a stand-in for its API
```

There are nineteen tasks and no others. Every task names the directory its commands
run in, so a task gives the same result whatever directory `task` was started
from. Every task runs without a prompt, reads no interactive input, and reports
its outcome as its exit status: zero when every command it ran succeeded,
non-zero otherwise. The non-zero status is the task runner's own, not the status
of the command that failed, so read the diagnostic rather than the number. No
task installs a toolchain, an SDK, or a container runtime: a prerequisite that
is missing is reported, not repaired.

Nothing outside the task file depends on it. No application code starts `task`,
and the pull-request pipeline runs its lanes directly from
[`.github/workflows/ci.yml`](../.github/workflows/ci.yml), so the pipeline needs no
task runner on a runner.

### `task build`

| Property | Value |
| --- | --- |
| Command | none of its own. It runs exactly one platform task |
| Working directory | the repository root |
| Output | the output of the platform task it ran |
| Supported hosts | macOS, Linux, Windows |
| Prerequisites | those of the platform task it ran |
| Failure | non-zero, with one diagnostic naming the detected operating system and the three supported hosts |

`build` reads the operating system of the host and dispatches to exactly one
platform task: `build:macos` on macOS, `build:linux` on Linux, `build:windows`
on Windows. It runs no second platform task and holds no build command of its
own.

On a host that is none of the three, `build` exits non-zero with one diagnostic
that names the operating system it detected and the three supported hosts. It
runs no platform task, builds nothing, and cross-compiles nothing.

### The three platform tasks

| Task | Command | Working directory | Supported host | Output |
| --- | --- | --- | --- | --- |
| `build:macos` | `pnpm tauri build --bundles app`, then `sh tools/macos-linkage/check-linkage.sh` on the bundle's executable | the repository root | macOS only | the `.app` bundle, under `src-tauri/target/release/bundle/macos/` |
| `build:linux` | `pnpm tauri build` | the repository root | Linux only | Tauri's default Linux bundle selection, under `src-tauri/target/release/bundle/` |
| `build:windows` | `pnpm tauri build` | the repository root | Windows only | Tauri's default Windows bundle selection, under `src-tauri/target/release/bundle/` |

`build:macos` names the `app` bundle target, which is Tauri's supported macOS
`.app` bundle, and that bundle is the task's output. `build:linux` and
`build:windows` name no bundle target, so each produces the default selection
`src-tauri/tauri.conf.json` configures for its host: the Debian package, the RPM
package, and the AppImage on Linux; the MSI installer and the NSIS installer on
Windows.

**`build:macos` checks the linkage of the bundle.** After the build, it runs
[`tools/macos-linkage/check-linkage.sh`](../tools/macos-linkage/check-linkage.sh)
on `synthesis.app/Contents/MacOS/synthesis`. The check reads each library the
executable loads (`otool -L`). Each library must be a system library (in
`/System/Library/` or `/usr/lib/`) or be inside the bundle. Otherwise the task
fails, names each library that does not pass, and states that the bundle cannot
start. The bundle is signed with the hardened runtime, and library validation
refuses every other library, for example a Homebrew dylib. For that reason,
`src-tauri/Cargo.toml` compiles every native library into the executable on
macOS (`vendored` or `static` features). A new dependency that brings a native
library must do the same. See
[`NLL-native-library-linkage.md`](../specifications/infra/NLL-native-library-linkage.md).

**These are native-host tasks.** Each builds for the host it runs on, names no
target triple, and configures no cross-compilation toolchain. Cross-compilation
is out of scope, and a later specification adds it if it is ever wanted. A
platform task that is started directly on a host that does not support its
target exits non-zero with one diagnostic that names the task, the host it
found, and the host it needs. It does not build another platform's bundle
instead.

**No platform build task publishes or deploys anything.** None pushes an
artifact to a registry or a store, uploads a bundle, creates or edits a release,
writes a version into a manifest, or changes any other release metadata. The
bundle stays in the build directory of the machine that ran the task.

#### Prerequisites of a platform task

A prerequisite that is missing fails the task with a non-zero exit status and
one diagnostic that names it. The task produces no partial bundle and reports no
success.

The task checks the host and the four prerequisites below before it starts the
build, and names the one that is missing. The operating-system SDK, the
compiler, the linker, and the tooling of a bundle target are named by the build
itself, because only the build knows which of them a selected target reaches
for.

Every platform task needs all of these:

- **Node.js** and **pnpm**, with the dependencies installed by `pnpm install`.
- The **Tauri CLI**, which is the `@tauri-apps/cli` development dependency that
  `pnpm install` obtains. The task resolves it through `pnpm`; it installs
  nothing.
- The **Rust toolchain** that
  [`src-tauri/rust-toolchain.toml`](../src-tauri/rust-toolchain.toml) pins, which
  is channel `1.95.0` and is the repository's single pin. The dependency tree
  needs rustc 1.95 and edition 2024, so an older toolchain fails.

Each host adds its own:

| Host | Operating-system SDK | Compiler and linker | Bundling and signing |
| --- | --- | --- | --- |
| macOS | the Xcode command line tools, which carry the macOS SDK and `otool` | `clang` and `ld` from those tools, plus `perl` and `make` (in `/usr/bin`) to compile OpenSSL from source | The `app` target needs no extra tool. The bundle is signed ad hoc (`signingIdentity` `"-"` in `src-tauri/tauri.conf.json`) with the hardened runtime. The task supplies no Apple signing identity and notarizes nothing. |
| Linux | the WebKitGTK 4.1 and GTK 3 development packages, which carry the headers Tauri links against | `cc` and `ld`, plus `pkg-config` to find the packages above | The Debian and RPM targets need the packaging tools of the host distribution, and the AppImage target needs network access on its first run, because the Tauri CLI obtains its tooling then. |
| Windows | the Windows SDK, and the WebView2 runtime at run time | the MSVC build tools, which carry `link.exe` | The MSI target needs the WiX toolset and the NSIS target needs NSIS. The Tauri CLI obtains each on its first run, so that run needs network access. The installers are unsigned unless the environment supplies a signing certificate, and this task supplies none. |

### `task build:host` and `task build:host:linux`

| Property | `build:host` | `build:host:linux` |
| --- | --- | --- |
| Commands | `cargo build --release --locked`, then `tools/environment-service/package.sh` | the same two commands in the image of `host/Dockerfile`, with `tools/environment-service/check-linkage.sh` between them |
| Working directory | `host/` | the repository root, and `host/` in the container |
| Output | `host/dist/synthesis-host-<system>-<processor>.tar.gz` with its SHA-256 sum | the same for Linux |
| Supported hosts | macOS and Linux | any host with a Docker daemon |
| Prerequisites | the pinned Rust toolchain, a C compiler, `cmake`, `perl`, and `curl` | a `docker` executable on `PATH` and a Docker daemon that answers |
| Failure | non-zero when the build or the package fails. A host that cannot run the service stops the task, and the message says what to use | non-zero when the build, the library check, or the package fails. A daemon that does not answer stops the task, and the message names it |

The environment service is the program `synthesis-host`. A remote environment
runs it. A development build of the desktop application takes the program from
`host/dist` when it connects to a host, so make the package for the system of
that host first. The build id of the package must be the one of the application:
after a change of a source file, make the package again.

`build:host:linux` takes the variable `ARCH`, which is `x86_64` or `aarch64`. The
default is the processor of the Docker daemon:

```bash
task build:host:linux ARCH=x86_64
```

The package also holds the ONNX Runtime library and the Microsandbox runtime,
which the script downloads one time and compares with pinned checksums. Run
`synthesis-host check` in an unpacked package to see if both work on a host.

### `task docker`

| Property | Value |
| --- | --- |
| Commands | three `docker build` commands, one per image |
| Working directory | the repository root |
| Output | three images in the local image store of the machine that ran the task |
| Supported hosts | any host with a container runtime |
| Prerequisites | the `docker` executable, and a running container runtime |
| Failure | non-zero, with one diagnostic naming the image that failed, or naming the runtime when none is available |

`docker` builds every locally buildable image the repository defines and no
other image. Each build uses the Dockerfile and the build context its owning
specification defines.

| Image | Dockerfile | Build context | Build argument |
| --- | --- | --- | --- |
| `ghcr.io/br5-tech/synthesis-agent-claude-code:<version>` | `docker/agent-images/claude-code/Dockerfile` | `docker/agent-images/claude-code` | none |
| `ghcr.io/br5-tech/synthesis-agent-codex:<version>` | `docker/agent-images/codex/Dockerfile` | `docker/agent-images/codex` | none |
| `ghcr.io/br5-tech/synthesis-agent-mistral-vibe:<version>` | `docker/agent-images/mistral-vibe/Dockerfile` | `docker/agent-images/mistral-vibe` | none |
| `synthesis-server:<version>` | `server/Dockerfile` | `server` | `SYNTHESIS_BUILD_VERSION=<version>` |

A vendor image keeps the repository portion of its `image_ref` in
[`docker/agent-images/manifest.toml`](../docker/agent-images/manifest.toml) and
takes the resolved version in place of the tag that reference carries. The task
reads that reference from the manifest rather than restating it, so the manifest
stays the only place in the repository that names an image reference and the two
can never drift. The
server image uses the local image name `synthesis-server`, which carries no
registry host, so a local image is never mistaken for the published one.

The server image receives the resolved version as the build argument
`SYNTHESIS_BUILD_VERSION`, so a container started from it reports that version
from `GET /v1/health`. The vendor images take no version build argument and
receive none: each pins its vendor CLI and its browser in its own Dockerfile.

`docker` builds each image for the platform of the host it runs on and produces
no multi-platform manifest list. Publication of the server image for both
supported platforms belongs to the release workflow.

An image build that exits non-zero stops the task at once, and the diagnostic
names the image that failed. A host with no container runtime is reported as one
diagnostic that names the runtime, rather than as a partially built set reported
as success.

#### The one shared version tag

Before the first image build, `docker` resolves one local build version, from
the first of these sources that yields a value:

1. the exact Git tag at `HEAD`, when `HEAD` carries one;
2. the short Git commit hash, when Git metadata is readable and no tag points at
   `HEAD`;
3. the literal string `undefined`.

This is the Git part of the version resolution of the server crate, in the same
order. A Git command that fails, and a Git executable that is absent, do not
fail the task: the resolution falls to the next source, so a copy of the source
that holds no Git metadata resolves `undefined` and the task continues.

The version is resolved once for each invocation and is the tag of every image
that invocation builds. The task adds no suffix for an unclean working tree, no
timestamp, no branch name, and no other value. The tags are therefore
deterministic: the same resolved version produces the same tag for the same
image on every machine, and a second run on an unchanged working tree produces
the same three tags. **No image is tagged `latest`.** When the resolved version
is `undefined`, the tag is the literal string `undefined`, which is a valid tag
and which reads as the same "no version was resolvable" that `GET /v1/health`
reports from an image built that way.

#### `task docker` publishes nothing

It pushes no image, logs in to no registry, reads no registry credential and no
repository secret, writes no digest or reference into
`docker/agent-images/manifest.toml`, and changes no release metadata. Every
image it produces exists in the local image store of the machine that ran it and
nowhere else.

A locally built vendor image therefore does not become the image the application
runs. The executor runs the image that the open project names for the vendor in
`.synthesis/project.toml` of the `synthesis` branch, under
`[dockerImages.<vendor>]`. It has no fallback to
a shipped image. A local build runs only when a project names it there.

### `task tests`

| Property | Value |
| --- | --- |
| Commands | the commands of each verification lane, in the pipeline's order |
| Working directory | each lane's own directory |
| Output | none. It verifies the working tree |
| Supported hosts | any host that satisfies the lanes' own prerequisites |
| Prerequisites | Node.js, pnpm and the installed dependencies, the pinned Rust toolchain, and `cargo-nextest` |
| Failure | non-zero, with output naming the lane that failed |

`tests` runs every verification lane
[`specifications/infra/CIP-ci-pipeline.md`](../specifications/infra/CIP-ci-pipeline.md)
defines, with each lane's commands in that specification's order and in each
lane's working directory. It adds no command of its own and changes none of
theirs.

| Lane | Commands | Working directory |
| --- | --- | --- |
| specification | `task specs` | see below |
| frontend | `pnpm test`, `pnpm build`, `pnpm exec tsc -p tsconfig.test.json --noEmit` | the repository root |
| application backend | `task tests:backend` | see below |
| agentic CLI mock | `task lint:mock`, `cargo nextest run` | `tools/agentic-cli-mock/` |
| server | `task lint:server`, `cargo build --locked`, `cargo nextest run --locked` | `server/` |
| environment service | `task lint:host`, `cargo nextest run --locked` | `host/` |

The specification lane and the application backend lane are reached through
`specs` and `tests:backend`, and the lint commands of the mock, server, and
environment service lanes through `lint:mock`, `lint:server`, and `lint:host`, rather than by restating their commands.
A task and a lane can therefore never name different commands or different
directories.

`tests` reports no GitHub check and blocks no merge: `CI / gate` stays the only
required check. Because the commands are the lanes' own, a green `task tests`
predicts a green pipeline run for the same working tree.

It runs the lanes' commands and not the pipeline's own setup steps: the pipeline
installs the frontend dependencies with `pnpm install --frozen-lockfile` and
copies `src-tauri/rust-toolchain.toml` into `server/` and
`tools/agentic-cli-mock/` before their cargo steps, and `task tests` does
neither. Do both by hand to make a local run match a pipeline run exactly.

### `task lint`

| Property | Value |
| --- | --- |
| Commands | `task lint:backend`, `task lint:mock`, `task lint:server`, `task lint:host` |
| Working directory | each crate's own directory |
| Output | the format differences and the Clippy findings. It changes no file |
| Supported hosts | any host that builds the four crates |
| Prerequisites | the pinned Rust toolchain with its `rustfmt` and `clippy` components, and the system packages the application crate links against |
| Failure | non-zero, with output naming the crate that failed |

Each crate task runs two commands in its crate's directory. A command exiting
non-zero fails the task at once, and the command after it does not run.

| Task | Commands | Working directory |
| --- | --- | --- |
| `lint:backend` | `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` | `src-tauri/` |
| `lint:mock` | `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` | `tools/agentic-cli-mock/` |
| `lint:server` | `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` | `server/` |
| `lint:host` | `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, which also checks the application crate as it is with no window system | `host/` |

These are the first commands of the four Rust lanes of the pipeline. The
`rustfmt.toml` at the repository root is the format configuration of all four
crates. Clippy denies every warning. A finding that the code cannot avoid gets
`#[allow(clippy::<lint>)]` on the smallest item, with a comment that gives the
reason. No lint task changes a file: to apply the format, run `cargo fmt` in the
crate's directory, and apply each Clippy fix by hand or with `cargo clippy --fix`.
See
[`specifications/infra/CIP-ci-pipeline.md`](../specifications/infra/CIP-ci-pipeline.md)
CIP-FR-TGQF.

### `task specs`

| Property | Value |
| --- | --- |
| Commands | `python3 tools/spec-check/spec_check.py` |
| Working directory | the repository root |
| Output | one line per violation, then a summary counting specs, identifiers and citations |
| Hosts | any host carrying Python 3 |
| Prerequisites | Python 3. No Node, no Rust toolchain, and no install step |
| Fails when | any specification is malformed, two specifications share a code, or a cited requirement identifier resolves to nothing |

Every requirement and scenario in this project is named by identifier from Rust
and TypeScript comments, from test names, and from other specifications. `specs`
reads those references and reports each one that no specification defines, which
is what stops a rename or a retired identifier from breaking the corpus
silently. It is read-only and writes nothing. See
[`specifications/infra/SPC-specification-consistency.md`](../specifications/infra/SPC-specification-consistency.md).

### `task tests:backend`

| Property | Value |
| --- | --- |
| Commands | `task lint:backend`, then `cargo nextest run --profile ci` |
| Working directory | `src-tauri/` |
| Output | none. It verifies the crate |
| Supported hosts | any host that builds the application backend |
| Prerequisites | the pinned Rust toolchain, `cargo-nextest`, and the system packages the crate links against |
| Failure | non-zero. A command exiting non-zero fails the task at once, and the commands after it do not run |

### `task uat:dind`

| Property | Value |
| --- | --- |
| Commands | `TMPDIR=/tmp cargo test --lib -- --ignored --test-threads=1 --nocapture dind_uat` |
| Working directory | `src-tauri/` |
| Output | one line for each launch shape: `PASS shape N`, `SKIP shape N: <reason>`, or `FAIL shape N: <step>: <cause>` |
| Supported hosts | macOS and Linux |
| Prerequisites | a `docker` executable on `PATH`, a Docker daemon that answers, and access to the public registry. Shape 3 also needs Microsandbox: Linux with `/dev/kvm`, or Apple Silicon |
| Failure | non-zero when a shape fails. A missing `docker` executable or a daemon that does not answer stops the task before any test runs, and the message names which one |

The Docker-in-Docker acceptance test runs the production launch with real
Docker in the three launch shapes: isolation None, Microsandbox with the host
socket, and Microsandbox with a Docker daemon in the VM. Each shape builds its
own image from a dedicated Dockerfile under
[`tests/dind-uat/`](../tests/dind-uat/), as the project's own image, and runs one
Rust test that starts Postgres through Testcontainers. The settings of each shape
are written to the stored project and global settings, and the application reads
them as a graduation launch does. A shape that needs Microsandbox on a host that
cannot run it prints a skip. `task tests` does not run this task, and no pipeline
lane runs it. See
[`specifications/tools/EAC-execute-agent-cli.md`](../specifications/tools/EAC-execute-agent-cli.md)
EAC-FR-UDQN.

### `task uat:environment`

| Property | Value |
| --- | --- |
| Commands | `task build:host:linux`, then `cargo test --locked --test real_host -- --ignored --nocapture` |
| Working directory | `host/` |
| Output | the time of the installation and the result of the test |
| Supported hosts | macOS and Linux |
| Prerequisites | the pinned Rust toolchain, `ssh-keygen`, a `docker` executable on `PATH`, a Docker daemon that answers and allows privileged containers, and access to the images `ubuntu:24.04` and `alpine:3` |
| Failure | non-zero when the build or the test fails. A missing `docker` executable or a daemon that does not answer stops the task before any test runs, and the message names which one |

The test starts a container with systemd, an SSH server, and a Docker daemon, and
uses it as an author uses a server. It connects over SSH, installs the service,
and starts a run. It cuts the connection in the first turn, and the run must
complete on the host. It then restarts the host in the middle of a run, with the
key of the secrets on the laptop alone and with the key also on the host. No file
of the host can hold the token of the agent. The test removes its container.
`task tests` does not run this task, and no pipeline lane runs it.

### `task uat:openspec`

| Property | Value |
| --- | --- |
| Commands | `TMPDIR=/tmp cargo test --lib -- --ignored --test-threads=1 --nocapture openspec_uat_cli` |
| Working directory | `src-tauri/` |
| Output | one line for each test, and for a failed test the CLI version, the subcommand, and the compared value |
| Supported hosts | macOS and Linux |
| Prerequisites | the OpenSpec CLI (`npm install -g @fission-ai/openspec`), version 1 or later, on `PATH` or named by `OPENSPEC_UAT_BIN`, and `git` |
| Failure | non-zero when a test fails. A missing CLI stops the task before any test runs |

The OpenSpec acceptance tests run the application's OpenSpec reads, validation,
apply progress, Spec Map index, archive, and failure classes against the real
CLI, on projects that the CLI makes with `openspec init` in temporary folders.
Set `OPENSPEC_UAT_BIN` to the path of another `openspec` executable to test a
second CLI version before users update to it. `task tests` does not run this
task, and no pipeline lane runs it. See
[`specifications/infra/OAT-openspec-acceptance-tests.md`](../specifications/infra/OAT-openspec-acceptance-tests.md).

### `task uat:openspec-image`

| Property | Value |
| --- | --- |
| Commands | `TMPDIR=/tmp cargo test --lib -- --ignored --test-threads=1 --nocapture openspec_uat_image` |
| Working directory | `src-tauri/` |
| Output | one line for each test |
| Supported hosts | macOS and Linux |
| Prerequisites | a `docker` executable on `PATH`, a Docker daemon that answers, and access to the base image of the agent Dockerfile |
| Failure | non-zero when a test fails. A missing `docker` executable or a daemon that does not answer stops the task before any test runs, and the message names which one |

The image test builds `docker/agent-images/claude-code/Dockerfile` as a project
image and runs the application's image probe against it. The probe must find
the OpenSpec version that the Dockerfile pins. Two small images from the same
base prove that an image with no CLI and an image with a CLI below version 1
are refused. `task tests` does not run this task, and no pipeline lane runs it.

### `task uat:mistral-vibe`

| Property | Value |
| --- | --- |
| Commands | `TMPDIR=/tmp cargo test --lib -- --ignored --test-threads=1 --nocapture mistral_vibe_uat` |
| Working directory | `src-tauri/` |
| Output | one line for the test |
| Supported hosts | macOS and Linux |
| Prerequisites | a `docker` executable on `PATH`, a Docker daemon that answers, and access to `debian:13-slim` and PyPI. No Mistral API key |
| Failure | non-zero when the test fails. A missing `docker` executable or a daemon that does not answer stops the task before the test runs, and the message names which one |

The test runs the real Mistral Vibe CLI, at the version that its agent image
pins, through the executor and the tool server of the application. Only the
Mistral API is a stand-in. Run it before you raise the version of the CLI.
`task tests` does not run this task, and no pipeline lane runs it.

## Development

Day-to-day commands stay runnable by hand. Every command the task file holds can
be typed directly in the working directory the task names, with the same
outcome.

```bash
pnpm install                # obtain the frontend dependencies
pnpm tauri dev              # run the full desktop application
pnpm dev                    # the frontend alone, on port 1420
cd src-tauri && cargo check # a quick backend check
```

Read [`CLAUDE.md`](../CLAUDE.md) for the repository's own rules and the definition
of done for a change. Read [`README.md`](README.md) in this directory for the
architecture.

## How we develop this project

In this project, the specification comes before the code.

1. A change starts as a specification in `specifications/`. The folders are `ui/`, `core/`, `ai/`, `tools/`, `server/`, and `infra/`. Each specification has a three-letter code, and each requirement has an identifier such as `TSK-FR-28`.
2. The code implements the specification. Code comments and test names cite the identifiers of the requirements that they implement or verify.
3. `task specs` checks that every cited identifier exists in a specification.

The repository contains two Claude Code skills for this process, in `.claude/skills/`: `analyst` writes and changes specifications, and `engineer` implements them. All documentation uses Simplified Technical English (ASD-STE100). The product vocabulary, and the internal names that code and specifications keep, are in `specifications/core/PVC-product-vocabulary.md`.

## Repository layout

| Path | Contents |
| --- | --- |
| `src/` | The user interface: React 19, TypeScript, and Vite. |
| `src-tauri/` | The desktop backend: the Rust crate `synthesis_lib`. |
| `host/` | The environment service: the desktop backend as a program with no window, for remote environments. |
| `server/` | An optional standalone Rust service: an application service and a relay for remote clients. |
| `docker/agent-images/` | The reference container images for Claude Code and Codex. |
| `resources/` | Built-in prompts for the agent loops, built-in skills, and the flows of this project. |
| `specifications/` | The specifications. They are the source of truth for all behavior. |
| `tools/` | The specification checker and a mock agent CLI for tests. |
| `api/` | The OpenAPI description of the server. |
| `fixtures/` | Test fixtures that the frontend and the backend share. |
| `docs/` | The architecture and development documentation. |
| `.synthesis/` | The proofs of delivery of this repository. The project uses its own application, and its drafts, notes, and settings are on the `synthesis` branch. |

## Recommended IDE setup

[VS Code](https://code.visualstudio.com/) with the
[Tauri](https://marketplace.visualstudio.com/items?itemName=tauri-apps.tauri-vscode)
and
[rust-analyzer](https://marketplace.visualstudio.com/items?itemName=rust-lang.rust-analyzer)
extensions.
