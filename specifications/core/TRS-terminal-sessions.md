# Terminal sessions

**Spec code:** `TRS`

## Intent
The backend module that runs the author's own interactive terminals. A terminal session is a process on a pseudo-terminal, bound to one worktree or one active work stream of the open project: a shell on the host, a shell in a new container of the project's agent environment, a shell in the micro VM that a graduation queue already runs, or a fresh interactive session of an agentic CLI. The author uses it to look at and change the code in a checkout while agents work there, or after they stop. A session outlives the tab that shows it and keeps its output history in memory. Where tmux is usable on the host, a Host shell or an Agent CLI on the host is **persistent**: it runs in a tmux server that belongs to the application, and it keeps running when the project closes or the application exits or restarts. When the project opens again, the author finds it with its recent output, because a long shell or agent session must not die with the IDE. On macOS, the tmux server runs as a launch agent of the application, because macOS ends every process that a quit application leaves behind. Every other session ends when the author closes it, when its target is removed, or when the project closes. A session whose process ends on its own, for example after `exit` in its shell, goes from the list at once, because a finished terminal has nothing more to do. Out of scope: the panel and the tab that show sessions (`../ui/TRM-terminals.md`); any agent turn, which is `../tools/EAC-execute-agent-cli.md`'s headless path; Windows, where no terminal is offered; remote and mobile sessions, which reach no terminal; persistence of a Container shell, a Microsandbox shell, and an Agent CLI in a container or a dev container.

## Functional requirements

### Sessions and limits
1. **TRS-FR-YYER** A terminal session is one process that this module runs on a pseudo-terminal for one project. It is bound at creation to one target, a worktree or an active work stream of that project, to one kind, and, for an Agent CLI, to one vendor. None of these changes during the session's life.
2. **TRS-FR-AYCY** The module holds at most 16 sessions for each project, in every state, restored sessions included. `create_terminal` past that limit returns `terminal_limit_reached` and starts nothing.
3. **TRS-FR-IZWM** Each session keeps an **output history** of at most 4 MiB in memory: every byte the process wrote, in order, after the restored scrollback of TRS-FR-TCBS where the session is restored. When new output passes the cap, the module drops the oldest bytes first, up to the start of a line where the dropped range holds a line break.
3. **TRS-FR-KKZU** The history keeps the **terminal modes** of the bytes it drops: the DEC private modes 1, 7, 25, 47, 1000, 1002, 1003, 1004, 1005, 1006, 1015, 1016, 1047, 1049 and 2004, and the keypad mode. `ESC c` sets them to their defaults. The history starts with the sequences that set each kept mode that is not at its default.
    - *Why:* a program such as Claude Code turns on mouse reporting and bracketed paste only at its start, and a terminal made again from a cut history needs them.
4. **TRS-FR-BWVT** The module never writes a session's history, its input, its environment, or its metadata to disk, to a log record, or to any store. The only exception is the image file of TRS-FR-ZDUI. The scrollback and the metadata of a persistent session are in the memory of the tmux server alone.
5. **TRS-FR-TEHT** Only a persistent session survives the application process. Nothing about any other session is kept. After an application start, `list_terminals` returns only the sessions that TRS-FR-IEKU restored.
6. **TRS-FR-LRYH** Each session gets a **label** at creation: the kind name (`Host shell`, `Container shell`, `Microsandbox shell`) or the vendor's display name for an Agent CLI, then a space and the lowest positive number that no current label of another session of the project holds with the same name.
7. **TRS-FR-VTYD** Every command of this module takes `project_id` and acts on the sessions of that project alone. `"terminals changed"` carries `project_id` and goes to the window of that project only (per `PWN-project-windows.md` PWN-FR-ISOL).

### Targets
8. **TRS-FR-ZCPH** `list_terminal_targets` returns one target for each worktree of `WTC-worktree-context.md` WTC-FR-04 that is not missing and is no stream's working copy, the active one first, and one target for each work stream of `WKS-work-streams.md` that is not missing. Each target names its branch, its run state, and the availability of each kind.
9. **TRS-FR-BGDL** A worktree target is identified by its path, and a work stream target by its stream id. The **queue scope** of a target is its stream id for a work stream and `worktree:<path>` for a worktree, the same key as the sandbox scope of `../tools/EAC-execute-agent-cli.md`.
10. **TRS-FR-QHKU** A Host shell is available on every target.
11. **TRS-FR-IRBL** A Container shell is available in a `vendor_images` project where the Docker backend is verified (per `GSS-global-settings-storage.md` GSS-FR-40) and the project configures an image for the vendor that `resolve_agentic_invocation` resolves for a `work` turn. In a `devcontainer` project, it is available where the dev container CLI is verified and the config is a file in the project root checkout.
12. **TRS-FR-KJYH** A Microsandbox shell is available only where the agent environment is `vendor_images`, the effective isolation for a launch of the target's queue scope is `microsandbox` (per `../tools/EAC-execute-agent-cli.md` EAC-FR-SNMS), and a VM of that scope runs now.
13. **TRS-FR-RCGL** An Agent CLI is offered for each CLI-kind vendor, `claude_code`, `codex`, `opencode` and `mistral_vibe`, whose integration is verified (per `AIC-agentic-integrations.md`). It runs in a dev container in a `devcontainer` project, in a Docker container where the Docker backend is verified and the project configures an image for that vendor, and on the host otherwise.
14. **TRS-FR-XXPE** Each kind that is not available carries one reason: `docker_unverified`, `vendor_image_unconfigured`, `devcontainer_not_ready`, `devcontainer_project`, `isolation_not_microsandbox`, `no_vm_running`, or `vendor_unverified`. `create_terminal` for a kind that is not available returns `kind_unavailable` with that reason and starts nothing.

### Launch
15. **TRS-FR-QPBL** A Host shell runs the user's login shell as an interactive login shell, with the target's directory, or the start folder of TRS-FR-ZZZN, as its working directory. The login shell is `SHELL` where it names an executable, else `/bin/zsh` on macOS and `/bin/bash` on Linux where they exist, else `/bin/sh`.
16. **TRS-FR-KMWO** A host process gets the environment of the application process with `TERM=xterm-256color` and `COLORTERM=truecolor` set. The process of a persistent session gets the environment of the tmux server, with the variables of this module given by `new-session -e`. A process gets no credential of `AIC-agentic-integrations.md` and no variable that this module adds beyond those two and the locale of TRS-FR-UIKT.
16. **TRS-FR-UIKT** Where none of `LC_ALL`, `LC_CTYPE` and `LANG` of the application process names a UTF-8 locale, a host process and the process of a persistent session also get `LANG`. On macOS its value is the system locale with `.UTF-8` where that locale is installed, else `en_US.UTF-8`. On Linux it is `C.UTF-8`.
    - *Why:* an application started from the Finder has no locale, and a program in the C locale shows text with special characters wrongly.
16. **TRS-FR-ZZZN** A create may name a start folder: a folder inside the target's directory, given relative to it. Only a Host shell takes a start folder; any other kind with one returns `start_folder_unsupported`. A start folder that escapes the target's directory, goes through a symbolic link, does not exist, or is not a folder returns `invalid_start_folder`. Both refusals start nothing.
17. **TRS-FR-ASKO** An Agent CLI on the host runs the verified executable of the vendor's integration with no argument, in the target's directory. The CLI uses the user's own login on this machine.
18. **TRS-FR-HXRL** A Container shell, a Microsandbox shell, and an Agent CLI that runs in a container go through the interactive launch of `../tools/EAC-execute-agent-cli.md` EAC-FR-CKGX, with the target's directory as the execution directory. This module creates no container and runs no process in a VM by any other route.
19. **TRS-FR-QDGW** Every Agent CLI session starts a fresh CLI session. It passes no resume argument and no session id. A Claude Code session reads no session-state directory of a graduation run (per `../tools/EAC-execute-agent-cli.md` EAC-FR-31), and a Mistral Vibe session reads none. A Codex session uses its login directory, which also holds its sessions (per `../tools/EAC-execute-agent-cli.md` EAC-FR-DQZP).
20. **TRS-FR-XXCY** A session that starts a container, a dev container, or a VM process is in the state `starting` until its process runs. The output that the start writes, such as each line of `devcontainer up`, goes into the history.
21. **TRS-FR-VGGS** A start that fails ends the session in the state `exited` with the end reason `start_failed` and one error line of at most 300 characters. The module writes that line into the history too.

### Input, output and flow control
22. **TRS-FR-HIIK** `attach_terminal` sends the whole history, with the mode sequences of TRS-FR-KKZU at its start, on the given channel first and then the live output, with no byte lost or sent twice between the two. A session has at most one attached channel. A new attach ends the earlier channel.
22. **TRS-FR-KXTD** The output of a session has a position, which grows by one with each byte. It starts at a random number, so an earlier position does not fit a restored session.
22. **TRS-FR-VQNB** An attach with `after` sends only the output after that position, with no mode sequences, and says `continued`. Where the history does not hold it, or it is more than `most`, the attach sends nothing and leaves no channel.
22. **TRS-FR-MOLC** An attach with `most` and no `after` sends at most that number of bytes from the end of the history, from the start of a line. The mode sequences then include the modes of the bytes that it leaves out.
23. **TRS-FR-PACY** The module sends output as binary frames of at most 64 KiB. A frame goes out at most 16 ms after its first byte was read.
24. **TRS-FR-VYIB** While more than 1 MiB that the module sent on the attached channel is not acknowledged, the module stops reading the session's output. It reads again when the unacknowledged amount is 256 KiB or less. `acknowledge_terminal_output` reports the bytes the tab has consumed.
25. **TRS-FR-KENG** While no channel is attached, the module keeps reading the session's output into the history, so a process never stops on a hidden or closed tab.
26. **TRS-FR-AVNH** `write_terminal_input` writes its bytes to the session's pseudo-terminal unchanged. One call carries at most 64 KiB. A session that is not `running` returns `terminal_not_running` and receives nothing.
26. **TRS-FR-ZDUI** `save_terminal_paste_image` writes the bytes of a pasted image to a new file with a random name in the folder `synthesis-paste` of the system temporary folder, and returns the absolute path. The type is PNG, JPEG, GIF or WebP, and the bytes are at most 20 MiB. It first removes the files of that folder that are older than 24 hours.
26. **TRS-FR-QTAW** `save_terminal_paste_image` for a session whose `runs_in` is not `host` returns `image_paste_unsupported` and writes nothing. Another type returns `unsupported_image_type`, more bytes return `input_too_large`, and a session that is not `running` returns `terminal_not_running`. A failed write returns `write_failed` and emits a `WARN` record with no image bytes.
27. **TRS-FR-UNIL** `resize_terminal` sets the window size of the pseudo-terminal, and of the terminal in the container or VM for those kinds. It accepts 2 to 1000 columns and 1 to 500 rows, and returns `invalid_size` for any other value.
27. **TRS-FR-GSYR** `write_terminal_input` puts its bytes last in an input queue of the session and returns. One writer thread of the session writes the queue to the pseudo-terminal in order, so a process that does not read its input never blocks the command (per `CEX-command-execution.md` CEX-FR-VWRP).
27. **TRS-FR-DUME** While the input queue of a session holds more than 1 MiB, `write_terminal_input` returns `input_backlog_full` and queues nothing. `resize_terminal` and `acknowledge_terminal_output` return without waiting for the process, the container, or the VM.
28. **TRS-FR-NULR** `detach_terminal` ends the attached channel and changes nothing about the process. A detach of a session that is not `running` or `starting` also drops its history.

### Lifetime
29. **TRS-FR-DVBF** When the process of a session ends on its own, with any exit code, the module removes the session and its history as TRS-FR-CXSV does, with no signal. A failed start (TRS-FR-VGGS), a stopped VM (TRS-FR-HWNA), and a lost client (TRS-FR-CKIC) keep the session in `exited` until it is closed.
30. **TRS-FR-CXSV** `close_terminal` ends the session in any state. It removes the tmux session of a persistent session, sends `SIGHUP` to the process group, sends `SIGKILL` after 3 seconds where a process still runs, removes the container or dev container of the session, drops the history, and removes the session.
31. **TRS-FR-OTLH** A project close ends every session of that project, and an application exit ends every session, on the terms of TRS-FR-CXSV. For a persistent session, both end only the tmux client: the tmux session, its process, and the tmux server keep running. Neither asks for a confirmation from this module. The stop of the work of a project in a remote environment (`RNV-remote-environments.md` RNV-FR-STOP) is the exception: it ends each session as `close_terminal` does.
32. **TRS-FR-KOYL** `set_terminal_pinned` sets or clears the session's **pinned** flag and does nothing else. The flag is in memory and goes with the session. A persistent session also keeps it in its tmux session (TRS-FR-QMZM). A pinned session ends on a close, a project close, and an application exit as any other does.
32. **TRS-FR-BTMT** `set_terminal_label` trims the given label and sets it as the session's label, and does nothing else. An empty label, or one longer than 64 characters after the trim, returns `invalid_label` and changes nothing. Two sessions can have the same label. A persistent session also keeps the label in its tmux session (TRS-FR-QMZM).
32. **TRS-FR-DOMD** `set_terminal_theme` sets the session's **theme** override to one of `paper`, `sand`, `mist`, `night`, `ember`, or clears it with null, and does nothing else. Any other value returns `invalid_theme`. A new session has no override. A persistent session also keeps the override in its tmux session (TRS-FR-QMZM).
33. **TRS-FR-EHXS** The module emits one `"terminals changed"` after each create, each change of state, each pin change, each label change, each theme change, each change of a target's run state, each close, and each removal of TRS-FR-DVBF.
34. **TRS-FR-HWNA** A Microsandbox shell ends with the end reason `vm_stopped` when its VM stops or reboots (per `../tools/EAC-execute-agent-cli.md` EAC-FR-INWE). The module never boots, reboots, or keeps a VM for a session.

### Target gone
35. **TRS-FR-RKAW** A target is **gone** when `WTC-worktree-context.md` removes its worktree or reports it with `is_missing = true`, when `WKS-work-streams.md` deletes or removes its stream, or when its directory is not found at a check. The module checks the directory of each target with a `starting` or `running` session every 5 seconds.
36. **TRS-FR-NPDK** When a target is gone, each of its sessions in `starting` or `running` ends as TRS-FR-CXSV ends it, tmux session included, except that the session and its history stay. The session goes to the state `target_gone`. A session that had ended already also goes to `target_gone`.
37. **TRS-FR-EJWM** The module never creates, restores, or registers a worktree, a branch, a work stream, or a directory, and never restarts a session. `create_terminal` on a gone target returns `target_gone`.

### Busy target
38. **TRS-FR-LUUX** A target is **busy** while a run holds its queue (per `GRD-graduation.md` GRD-FR-ZVNO). Each session and each target carries the id of that run as `busy_run_id`, or null. A busy target refuses no terminal.

### Persistent sessions
39. **TRS-FR-OMYR** tmux is **usable** when `tmux -V` reports version 3.2 or later. The module finds `tmux` on the `PATH` of the user's login shell, else in `/opt/homebrew/bin`, `/usr/local/bin`, and `/usr/bin`. It checks at each create. No setting turns persistence on or off.
    - *Why:* an application that Finder starts on macOS has a short `PATH` that does not hold Homebrew.
40. **TRS-FR-FKVW** A Host shell and an Agent CLI with `runs_in = host` are **persistent** where tmux is usable at their create. Every other kind, and a host session created while tmux is not usable, runs on a pseudo-terminal of its own as TRS-FR-QPBL and TRS-FR-ASKO say, and is not persistent.
41. **TRS-FR-ZOZO** Every persistent session runs in one tmux server of the application, on the socket name `synthesis` (`tmux -L synthesis`). The module never reads, changes, or ends another tmux server or a session of one.
41. **TRS-FR-GJTU** On macOS 13 or later, in a bundled application, the tmux server runs as a launch agent of the bundle: label `tech.br5.synthesis.tmux`, from `Contents/Library/LaunchAgents/tech.br5.synthesis.tmux.plist`, with `RunAtLoad` and `KeepAlive` false. Neither a quit nor a force stop of the application ends that server.
    - *Why:* at a quit, macOS force-quits each process that the application leaves behind, a launchd job that the application loads included, unless Background Task Management manages it.
41. **TRS-FR-EPDW** The agent runs the application executable with the argument `--tmux-server`, which starts no part of the application. It finds tmux as TRS-FR-OMYR says and replaces itself with `tmux -u -L synthesis -f /dev/null -D`. Where a server answers on the socket already, it exits with status 0. Where it finds no usable tmux, it exits with a non-zero status.
41. **TRS-FR-GGBW** Before each create of a persistent session on macOS, the module checks with a call that starts no server whether the server answers. Where it does not answer, the module registers the agent through `SMAppService` where its status is not enabled, starts it with `launchctl kickstart`, and waits at most 15 seconds for an answer.
41. **TRS-FR-QTXR** Where the agent cannot serve, the module emits a `WARN` record that names the cause and starts the server with the create, as on Linux. The causes are: no bundle, macOS older than 13, a refused registration, a status that is not enabled, a failed start, and no answer in 15 seconds.
    - *Why:* `pnpm tauri dev` runs no bundle, and the user can turn the agent off in the Login Items of System Settings.
41. **TRS-FR-BPWZ** With a server of the agent, the command list of a create holds no `start-server` and ends with `set-option -s exit-empty on` after `new-session`. Thus the server ends with its last session, and the agent stays registered. Where such a create fails, the module sets `exit-empty` on again, best effort. The server has the environment of the agent from launchd.
    - *Why:* `tmux -D` turns `exit-empty` off, and an empty server with it on ends before the first session exists.
42. **TRS-FR-ANJK** The server shows a session as a plain terminal: no status bar, no prefix key and no key binding, so no key detaches the client; mouse off, so the terminal handles the mouse and tmux makes no mouse binding; no alternate screen in the client; and a history limit of 10,000 lines (per `../ui/TRM-terminals.md` TRM-FR-DTCA).
42. **TRS-FR-ZEQC** The server gives its client terminal the `hyperlinks` feature, so the OSC 8 hyperlinks of a program reach the tab (per `../ui/TRM-terminals.md` TRM-FR-QMVZ). A tmux server that does not know the feature sends the text of a hyperlink with no link.
42. **TRS-FR-WINB** While the program in a persistent session has mouse reporting on, the tmux server turns the same mouse mode on in its client and gives each mouse report of the client to the program unchanged.
43. **TRS-FR-BHCB** The module creates a persistent session with `new-session -d`, with the working directory of TRS-FR-QPBL or TRS-FR-ASKO as its start directory and the environment of TRS-FR-KMWO. Its name is `syn-`, the first 12 hex digits of the SHA-256 of the project key (`DVC-devcontainer-environment.md` DVC-FR-QGUT), `-`, and the session id. A `tmux attach-session` client is the process on the session's pseudo-terminal.
44. **TRS-FR-FIIJ** When a tmux call of a create fails, the module emits a `WARN` record, removes the tmux session where one exists, and starts the session as a session that is not persistent.
45. **TRS-FR-QMZM** The tmux session holds the metadata of the session as session options: `@synthesis_project` (the project key), `@synthesis_label`, `@synthesis_target`, `@synthesis_kind`, `@synthesis_vendor`, `@synthesis_runs_in`, `@synthesis_pinned`, `@synthesis_theme`, and `@synthesis_created_at`. A pin change sets `@synthesis_pinned`, a label change sets `@synthesis_label`, and a theme change sets `@synthesis_theme`, with an empty value for no override. A session that has no `@synthesis_theme` has no override.
46. **TRS-FR-TCRD** Input for a persistent session waits in the queue (TRS-FR-GSYR) until the tmux client of the moment gives its first output, for at most 5 seconds. tmux on Linux throws away input that comes before its client shows the session.
46. **TRS-FR-CKIC** When the tmux client ends while its tmux session and process live, and the module did not end the client, the module attaches a new client. After 3 clients that end in 10 seconds, the session goes to `exited` with the end reason `client_lost` and a `WARN` record, and its tmux session stays.
46. **TRS-FR-HKHF** A failed attach of a new client and a failed check of the pane end a persistent session as TRS-FR-CKIC does, with the end reason `client_lost`, and its tmux session stays.
47. **TRS-FR-KBOS** The tmux server keeps the pane of a process that ended. When the process of a persistent session ends, the module reads its exit status, removes the tmux session, and removes the session as TRS-FR-DVBF says. A tmux session that ends with no exit status also removes the session.
48. **TRS-FR-IEKU** When a project window opens a project, the module reads from the socket each tmux session whose `@synthesis_project` is that project's key and that it does not hold yet. It adds each one with its id and metadata, `persistent = true`, in the state `running`, and then emits one `"terminals changed"`.
49. **TRS-FR-HJZR** The module does not add a restored tmux session whose process ended. A restored session whose process ends before its first client attaches leaves the list as TRS-FR-DVBF says. The module removes each such tmux session and emits one `INFO` record for it.
50. **TRS-FR-QCOP** A restored session whose target is gone (per TRS-FR-RKAW) goes to `target_gone` on the terms of TRS-FR-NPDK, and its tmux session is removed.
51. **TRS-FR-TFAN** The module restores tmux sessions in the order of their creation time while the project holds fewer than 16 sessions. A tmux session past the limit stays alive and is not listed.
52. **TRS-FR-TCBS** A restored live session's history starts with the pane's lines above the visible screen (`capture-pane -p -e -J`), each line break as CR LF, cut to 4 MiB, then one line feed for each client row. The client's live output and screen redraw follow, so the visible screen is in the history once.

### Security and reach
53. **TRS-FR-CLDC** The module applies no credential masking to the input or the output of a session. No log record of this module carries input, output, a path, or an environment value. Records name the session id, the kind, the vendor, where it runs, and the state.
54. **TRS-FR-FDXW** No agent loop, tool, or remote session reaches a session. The commands of this module are Tauri commands of the project window alone, no loop or tool calls an API of this module, and the remote session relay forwards none of them (per `../server/SRB-server-relay-boundary.md`).
55. **TRS-FR-YZMR** On Windows, every command of this module returns `platform_unsupported` and starts nothing.
56. **TRS-FR-LXIE** The module emits an `INFO` record under the `backend` domain when a session starts, ends, or goes to `target_gone`, and when it is closed. It emits an `INFO` record for each restored session. A failed start, a failed write, a failed container removal, a failed restore, and a failed tmux call each emit a `WARN` record that names the cause.
57. **TRS-FR-GOZX** The module emits an `INFO` record under the `backend` domain when it registers the launch agent and when it starts it (TRS-FR-GGBW).

### Persistence status
58. **TRS-FR-YRLA** `terminal_persistence_status(project_id)` returns `available` where tmux is usable and, on macOS, the agent's status is enabled or not registered; `needs_approval` where the agent's status requires approval; and `unavailable` otherwise, also with no bundle or on macOS older than 13. It registers nothing and starts nothing.
59. **TRS-FR-JMUM** `open_login_items()` opens the Login Items of System Settings through `SMAppService`. Where that is not available, it returns `platform_unsupported`. A failure returns `open_failed` and emits a `WARN` record.
60. **TRS-FR-NMKC** Where the server answers before a create on macOS, the agent is enabled, and the server's process id is not the process id of the agent's launchd job, the module emits a `WARN` record with the cause `foreign_server`. The create uses that server, because sessions live in it.

## Contract surface

### Tauri commands
Names match `../ui/TRM-terminals.md` byte-for-byte:

- `"list terminal targets"` → `list_terminal_targets(project_id)` → `[TerminalTarget]`. No side effect.
- `"list terminals"` → `list_terminals(project_id)` → `[TerminalSummary]`. No side effect.
- `"create terminal (target, kind, vendor, start folder)"` → `create_terminal(project_id, target, kind, vendor?, start_folder?)` → `TerminalSummary`. `start_folder` is a path relative to the target's directory, with `/` separators. Side effects: a process, and for some kinds a container, a dev container, or a tmux session; one `"terminals changed"`.
- `"attach terminal (id, output, after, most)"` → `attach_terminal(project_id, terminal_id, output: Channel<bytes>, after?, most?)` → `TerminalAttachment`. Side effect: an earlier channel of the session ends.
- `"detach terminal (id)"` → `detach_terminal(project_id, terminal_id)` → `()`. Side effect: the channel ends, and the history goes where TRS-FR-NULR says.
- `"write terminal input (id, data)"` → `write_terminal_input(project_id, terminal_id, data: bytes)` → `()`.
- `"save terminal paste image (id, image)"` → `save_terminal_paste_image(project_id, terminal_id, mime, bytes)` → `string`, the absolute path of the file. Side effect: one file in the paste folder; older files there are removed (TRS-FR-ZDUI).
- `"resize terminal (id, cols, rows)"` → `resize_terminal(project_id, terminal_id, cols, rows)` → `()`.
- `"acknowledge terminal output (id, bytes)"` → `acknowledge_terminal_output(project_id, terminal_id, bytes)` → `()`.
- `"set terminal pinned (id, pinned)"` → `set_terminal_pinned(project_id, terminal_id, pinned)` → `TerminalSummary`. Side effect: one `"terminals changed"`.
- `"set terminal label (id, label)"` → `set_terminal_label(project_id, terminal_id, label)` → `TerminalSummary`. Side effect: one `"terminals changed"`.
- `"set terminal theme (id, theme)"` → `set_terminal_theme(project_id, terminal_id, theme: string | null)` → `TerminalSummary`. Side effect: one `"terminals changed"`.
- `"terminal persistence status"` → `terminal_persistence_status(project_id)` → `"available" | "needs_approval" | "unavailable"`. No side effect (TRS-FR-YRLA).
- `"open login items"` → `open_login_items()` → `()`. Side effect: System Settings shows Login Items (TRS-FR-JMUM).
- `"close terminal (id)"` → `close_terminal(project_id, terminal_id)` → `()`. Side effects: the process ends, the container or the tmux session goes, the history and the session are removed; one `"terminals changed"`.

### Events (Tauri event bus)
- `"terminals changed"` — payload `{ project_id }` (TRS-FR-EHXS).

### Payload shapes
```
TargetRef =
    { kind: "worktree", path }
  | { kind: "work_stream", stream_id }

TerminalTarget {
  target:              TargetRef,
  name,                // the worktree directory's basename, or the stream name
  branch?,
  is_active_worktree,
  busy_run_id,         // the run that holds the target's queue, or null
  kinds:               [KindAvailability]
}

KindAvailability {
  kind:      "host_shell" | "container_shell" | "microsandbox_shell" | "agent_cli",
  vendor?,   // agent_cli only: "claude_code" | "codex" | "opencode"
  runs_in:   "host" | "docker" | "devcontainer" | "microsandbox",
  available: bool,
  reason?    // TRS-FR-XXPE, when not available
}

TerminalSummary {
  id,                  // unique across application processes
  label,               // TRS-FR-LRYH, TRS-FR-BTMT
  target:              TargetRef,
  target_name,
  branch?,
  kind,
  vendor?,
  runs_in,
  environment_name?,   // the container name, the dev container id, or the VM name
  state:               "starting" | "running" | "exited" | "target_gone",
  end_reason?:         "start_failed" | "vm_stopped" | "client_lost" | "target_gone",
  end_detail?,         // the error line of a failed start
  pinned,
  theme?,             // TRS-FR-DOMD: the override, or null
  busy_run_id,
  has_history,
  persistent,          // TRS-FR-FKVW
  created_at           // RFC 3339 UTC
}

TerminalAttachment {
  state,
  history_bytes,       // the size of the history sent before the live output
  position,            // the position of the output at the end of that history
  continued            // the history starts at `after`
}
```

Each message on the `output` channel is one binary frame of raw output bytes (TRS-FR-PACY).

Typed errors: `platform_unsupported`, `terminal_limit_reached`, `unknown_target`, `invalid_start_folder`, `start_folder_unsupported`, `unknown_terminal`, `target_gone`, `kind_unavailable` (with its reason), `terminal_not_running`, `invalid_size`, `invalid_label`, `invalid_theme`, `input_too_large`, `input_backlog_full`, `image_paste_unsupported`, `unsupported_image_type`, `write_failed`, `start_failed`, `open_failed`.

### Internal (Rust API, not registered as Tauri commands)
- `end_terminals_for_target(project_id, target)` — called by `WTC-worktree-context.md` and `WKS-work-streams.md` when a target is gone (TRS-FR-RKAW).
- `end_terminals_for_project(project_id)` and `end_all_terminals()` — project close and application exit (TRS-FR-OTLH).
- `restore_terminals_for_project(project_id)` — called when a project window opens a project (TRS-FR-IEKU).

## Non-functional requirements
- The pseudo-terminal layer runs on macOS and Linux. The Windows build compiles the module with every command returning `platform_unsupported`.
- The worst-case memory of output history is 16 sessions of 4 MiB for each project window. The tmux server holds at most 10,000 lines of scrollback for each persistent session, outside the application process.
- The check of the server, the registration, and the start of the launch agent (TRS-FR-GGBW) run on the blocking thread of the create, and the module never waits longer than 15 seconds for the agent.
- Persistence needs tmux 3.2 or later on the host. The application installs no tmux and starts no tmux server other than its own.
- A test that starts a real tmux server ends that server and removes its socket when the test ends, also when the test fails.
- A keystroke reaches the process with no batching delay on the input path. Output reaches the tab at most 16 ms after the process writes it, while the channel is not held back by flow control.
- A session never blocks the async runtime: the module reads and writes each pseudo-terminal on a task of its own.
- Each check of TRS-FR-RKAW, which opens repositories and lists worktrees, runs on a blocking thread, and so does the kill of the tmux session of a dead pane. A check that does not return is an `ERROR` record.
