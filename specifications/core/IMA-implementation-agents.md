# Implementation agents

**Spec code:** `IMA`
**HLD:** GR-1, GR-6

## Intent
An implementation agent is the agent that does one turn of a graduation run: the work, the review, or the merge. It can be local or remote. A run knows it through one port, `ImplementationAgent`, and never through a vendor, a protocol, a container, or a machine, so a new agent changes no rule of a run. The CLI adapter, the A2A adapter, and the ACP adapter implement that port. The CLI adapter reaches each coding-agent CLI through a second port, `CliAgent`, so a new CLI is one adapter and works in each place where a CLI can run. Out of scope: the CLI launch, which is `../tools/EAC-execute-agent-cli.md`'s; the wire protocols of the remote agents, which are `../tools/EAA-execute-a2a-agent.md`'s and `../tools/EAP-execute-acp-agent.md`'s; which agent the author selects, which is `AIC-agentic-integrations.md`'s; an agent that opens its own pull request; and the agents of a discussion.

## Functional requirements
1. **IMA-FR-RQZD** `ImplementationAgent` is the one port through which the application runs a turn on an implementation agent. It is an internal Rust API, registers no Tauri command, and no frontend call reaches it.
2. **IMA-FR-KWVB** The port has three adapters: **CLI** (`../tools/EAC-execute-agent-cli.md`), **A2A** (`../tools/EAA-execute-a2a-agent.md`), and **ACP** (`../tools/EAP-execute-acp-agent.md`).
3. **IMA-FR-HTJC** `agent_for(project_key, role, overrides)` resolves the agent of a role through `AIC-agentic-integrations.md` AIC-FR-19 and returns the adapter bound to it: a vendor with its model and its effort, or a protocol agent backend. A role is the selection key of a turn kind (per `../tools/EAC-execute-agent-cli.md` EAC-FR-IRRD).
4. **IMA-FR-XOPN** A run binds the port two times: as its **work agent** and as its **review agent**. The two can be different adapters.
5. **IMA-FR-YBGL** Each dispatch resolves its agent one time. The live turn of the run, the start of the turn, and the turn itself use that one resolution.
6. **IMA-FR-MDUA** An adapter resolves only what it uses. The A2A adapter, and the ACP adapter on a remote transport with no terminal image, resolve no image, no Docker backend, no isolation, no dev container, and no compute machine (per `REX-remote-execution.md` REX-FR-KIND).
   - *Why:* A remote agent has no local place, so a fault of a local place must not stop its turn.
7. **IMA-FR-PJWI** An `AgentTurn` names no vendor, model, effort, image, credential, container, or machine.
8. **IMA-FR-VLRO** After an answered turn of a work kind, the changes of the agent are in the execution directory. The adapter decides how they get there: a mount, served files, or the exchange branch of `GBX-git-branch-exchange.md`. The application makes each commit.
9. **IMA-FR-ZNKT** A `TurnReport` carries the process outcome, the exit code, the answer, the refusal, the session, the resume result, the usage, the failure line of the agent, the duration, and `may_still_run`. It carries no output stream of the agent.
10. **IMA-FR-GEXQ** `usage` holds the input tokens, the output tokens, and the cost in US dollars that the agent reported for the turn. It is null where the agent reported none. The adapter reads it, and nothing is estimated.
11. **IMA-FR-BIDY** A `TurnFailure` carries a code, a cause, the detail for the author, and `may_still_run`. The adapter writes the detail, on the terms of `GXD-graduation-execution.md` GXD-FR-WJOW. The causes are `not_started`, `machine_failed`, `work_not_delivered`, and `record_not_kept`.
12. **IMA-FR-OSUH** `may_still_run` is true where the adapter could not confirm that a local process of the agent ended. It is always false for a remote agent.
13. **IMA-FR-LTAM** `steering()` states how a steering message reaches the agent: `prompt` for an agent that takes a new prompt in each turn, or `on_read` for an agent that reads its messages through the author tools (per `GXD-graduation-execution.md` GXD-FR-IOWL).
14. **IMA-FR-WQCP** `check_start(role, step)` answers if the agent can start the role, from stored state alone. It opens no connection and reads no credential value. The step `configuration` checks the settings of the agent, and the step `machine` checks what the agent needs on this machine. The refusal codes are those of `GSU-graduation-start.md`.
14. **IMA-FR-JZOB** `reads_pushed_code()` answers if the agent reads the code from a pushed branch (per `GBX-git-branch-exchange.md`) and not from the directory of the turn.
15. **IMA-FR-JYFX** `check_tool` runs one fixed tool check in the environment of the agent. An adapter with no environment of its own answers `not_applicable`, and its turn goes on.
16. **IMA-FR-EUHN** The graduation loop, the start checks of a run, the stream update turn, and the spend ledger name no adapter, no CLI vendor, and no place where an agent runs. A source check proves this.
17. **IMA-FR-SARK** `CliAgent` is the port through which the CLI adapter reaches one CLI. Its adapters are Claude Code, Codex, and Mistral Vibe. Each one transcribes one protocol specification (per `../tools/EAC-execute-agent-cli.md` EAC-FR-11, EAC-FR-12, EAC-FR-MEEC).
18. **IMA-FR-NZGV** One registry lists the `CliAgent` adapters. No launch step of the CLI adapter names a vendor. A source check proves this.
19. **IMA-FR-TKLW** A `CliAgent` knows nothing of the place where it runs: Docker, a micro VM, a dev container, or a remote machine.
20. **IMA-FR-FHPO** The facts of each vendor are its id, its display name, its executable, its known dev container Feature, and if the application can run it. Each module that lists vendors reads them from the registry. OpenCode has facts and cannot run.
21. **IMA-FR-QXBE** A `CliAgent` must give its facts, its argument vector, and its reading of the answer. Each other function has a default, so a CLI with fewer abilities is a valid adapter.
22. **IMA-FR-DVMR** A CLI that cannot resume a session answers a resume with `resume_unavailable` before launch. A CLI that cannot attach MCP tools gets no served tools, and its turn is not steerable.
23. **IMA-FR-AGIC** A CLI that reads no activity from its output gives one `unrecognized` activity for each line. A CLI that reports no usage gives a null `usage`.
24. **IMA-FR-YIDD** A `CliAgent` can give variables that depend on the turn, such as a configuration that its CLI takes from its environment alone. None of them holds a secret, and a record can carry each one.
24. **IMA-FR-QKRJ** A `CliAgent` can name a report file that its CLI writes below the session directory. The adapter reads the usage and the failure message from the output of the CLI, from that report, or from both, and the failure message also from stderr. The answer of a turn never comes from a report.
24. **IMA-FR-OMUW** A `CliAgent` can declare the longest served tool call that its CLI holds open. A CLI that declares none holds a call for the time that the launch asks for.
24. **IMA-FR-KQKY** A `CliAgent` can give a fixed text that tells its agent how to call the served tools. The prompts of the application name each tool by its plain name, and only this text knows the call form of the CLI.
24. **IMA-FR-ULSJ** The launch credential of a CLI is an environment or a mount, and its form names no vendor.

## Contract surface
Internal Rust API of the module `implementation_agents`. No operation here has a UI consumer.

```
trait ImplementationAgent {
  identity()                → AgentIdentity
  steering()                → "prompt" | "on_read"
  check_start(role, step)   → ok | refusal code        // step: "configuration" | "machine"
  run_turn(turn: AgentTurn) → TurnReport | TurnFailure
  reads_pushed_code()      → boolean
  check_tool(check)         → ran | skipped | not_applicable | TurnFailure
}

AgentIdentity =
    { kind: "cli", vendor }
  | { kind: "protocol", backend_id, name, protocol, transport }

AgentTurn {
  kind:         TurnKind,
  task:         AgentTaskRequest,
  cancellation: CancellationToken,
  workspace:  { directory, queue_key | null, exchange | null, read_only_bundle | null },
  author:     { steering | null, permissions | null, author_desk | null,
                pull_request_desk | null, milestone_seed | null, addressable_ids },
  observers:  { activity | null, durable_output | null }
}

TurnReport {
  process_outcome, exit_code | null, response | null, refusal | null,
  session | null, resume_unavailable: bool, usage: TurnUsage | null,
  agent_failure: string | null, duration_ms, may_still_run: bool
}

TurnUsage   { input: integer, output: integer, money: number | null }

TurnFailure {
  code: string,
  cause: "not_started" | "machine_failed" | "work_not_delivered" | "record_not_kept",
  detail: string,              // what the author reads
  log_text: string | null,     // null where the text can hold credential material
  may_still_run: bool
}
```

`AgentTaskRequest`, the answer envelope, and the process outcomes are those of `../tools/EAC-execute-agent-cli.md`.

```
trait CliAgent {
  facts()                       → { id, display_name, executable, dev_container_feature | null }
  fresh_argv(request)           → string[]
  read_answer(output)           → envelope and session | refusal
  // with a default
  abilities()                   → { resume, served_tools, milestone_reminder, assigns_session }
  resume_argv(request, session) → string[]
  launch_files()                → LaunchFile[]
  effort_supported(effort)      → bool
  extra_environment(names)      → variables
  request_environment(request)  → variables of one turn, none a secret
  report_file(request)          → a path below the session directory | null
  longest_served_call()         → milliseconds | null
  served_tools_text()           → text for the agent | null
  session_state(is_mount)       → { env, target } | null
  credential_mount_env()        → string | null
  resume_conflict(token, mode)  → { recorded, current } | null
  local_credential(mode)        → the refusal of a credential that cannot leave this machine | null
  sign_in_help()                → what the author does where the login folder is missing | null
  final_event()                 → a test on a stdout line | null
  activity_filtered(line)       → activity
  call_parts(line)              → call parts | null
  reported_session(output)
  reported_failure(output, stderr, report)
  reported_usage(output, report)
}
```

## Non-functional requirements
- A new CLI is one `CliAgent` adapter, one row of the registry, one row of the settings catalog, and one row of the vendor list of the frontend. A new protocol is one `ImplementationAgent` adapter and its settings record.
- The stored form of an agent in a run record is `AgentIdentity`, so a record of an earlier build reads unchanged.
