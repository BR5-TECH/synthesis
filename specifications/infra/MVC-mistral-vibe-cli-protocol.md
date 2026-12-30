# Mistral Vibe CLI protocol

**Spec code:** `MVC`
**HLD:** GR-6

## Intent
The wire contract for driving the Mistral Vibe CLI non-interactively: the argument vector of a fresh turn and of a resumed one, the bytes on stdin, the variables that configure the CLI, the history entries that come back on stdout, the report that the CLI writes at its end, the exit statuses, the session identity, the one way the CLI authenticates, and its models and thinking levels. It exists because `../tools/EAC-execute-agent-cli.md` needs a contract it can generate and parse without guessing, and because an upgrade of this CLI must be a change to one protocol and not to the executor. This spec is the sole authority on how Mistral Vibe is invoked and how its answer is read. It describes one vendor and depends on no other vendor's protocol. Out of scope: the launch of a container, its mounts, its limits, and the normalized result, which are `../tools/EAC-execute-agent-cli.md`'s; the image, which is `AVI-agent-vendor-images.md`'s; the choice of the vendor, the model, and the level, and the stored API key, which are `../core/AIC-agentic-integrations.md`'s; and the meaning of the task and answer documents.

## Functional requirements

1. **MVC-FR-MIUD** Observation of version `3.2.9` establishes the elements of this protocol. That version is not a pin, and it restricts no image. An installed version that behaves differently is a change to this spec.
2. **MVC-FR-DGXC** The argument vector of a fresh turn is exactly the ordered sequence of the contract surface. A conditional element is present only under its stated condition.
3. **MVC-FR-FDGQ** The argument vector of a resumed turn is the ordered sequence of the contract surface. It carries `--resume <session_id>` in the place of `--session-id`, and it carries no `--model` and no `--thinking`.
   - *Why:* The CLI refuses both options on a resumed session as a usage error, and the session keeps the model and the level that it started with (observed).
4. **MVC-FR-XOTW** `-p` stands first and has no value, so the CLI is non-interactive and reads the whole prompt from stdin. The next element is an option, never a positional argument.
5. **MVC-FR-HRTX** `--output streaming` is always present.
6. **MVC-FR-LOQX** `--auto-approve` is always present.
   - *Why:* The container is the isolation boundary, and a headless run denies each tool call that asks for approval.
7. **MVC-FR-ABEA** `--trust` is always present. It trusts the working directory for this run alone and stores nothing.
   - *Why:* Without trust the CLI ignores the `AGENTS.md` files and the skills of the project.
8. **MVC-FR-NARI** A fresh turn carries `--session-id <uuid>` with the identifier that the executor made. Each history entry of the run names it in `sessionId`.
9. **MVC-FR-CKFB** The session of a run is the `sessionId` of its first history entry.
10. **MVC-FR-VMEF** A resume of a session that the CLI cannot find writes no entry and ends with status `1` (observed). It never starts a fresh session.
11. **MVC-FR-OQSV** `--model <model_id>` is generated only on a fresh turn and only when a model resolved. Without it, the CLI uses the default model of the Mistral account.
12. **MVC-FR-YDOA** `--thinking <effort_id>` is generated only on a fresh turn and only when an effort resolved.
13. **MVC-FR-EPOU** The CLI accepts the thinking levels `low`, `medium`, `high`, and `max` of the contract surface. It sends a level that the model does not have to the Mistral API as it is (observed), so a caller that needs the levels of a model enforces them.
14. **MVC-FR-WASU** `VIBE_MODELS` defines each model of the model table, so `--model` accepts it where the model catalog of the account does not list it. The CLI refuses a model that nothing defines as a usage error (observed).
15. **MVC-FR-RBQJ** Each launch sets the fixed variables of the contract surface. They stop telemetry, the update check, the generated session titles, and the connectors of the Mistral account.
    - *Why:* A connector gives a run the mail, the files, and the services of the author's Mistral account, and a run with `--auto-approve` would call them with no question.
16. **MVC-FR-WTTI** `VIBE_HOME=/home/agent/.vibe` addresses the session-state directory. It is read/write, it holds the sessions, the logs, and the reports, and it holds no credential.
17. **MVC-FR-UFRT** The CLI authenticates with a Mistral API key in `MISTRAL_API_KEY`. This is the only authentication of this protocol. A non-interactive run always obeys that variable. The launch mounts no login directory.
18. **MVC-FR-IFLN** The CLI writes the API key to no file and to no stream (observed).
19. **MVC-FR-SNIN** A launch that attaches the served tools (`../tools/EAC-execute-agent-cli.md` EAC-FR-HRTK) sets `VIBE_MCP_SERVERS` to the one-server document of the contract surface, in a fresh turn and in a resumed turn. The document names the variable of the token and never holds the token. A launch without served tools does not set it.
20. **MVC-FR-GVII** The agent calls a served tool from the tool `run_typescript`, as `tools.mcp_synthesis.<tool>`. The entry of the call names the tool `mcp_synthesis.<tool>` (observed).
20. **MVC-FR-EIOZ** The URL of `VIBE_MCP_SERVERS` carries the query `tools=<digest>`, where `<digest>` is the digest of the served tool set (`../tools/EAC-execute-agent-cli.md` EAC-FR-ELDP).
    - *Why:* The CLI keeps the tool list of a server on disk in `VIBE_HOME`, by its URL and not by its token, and it reads the server again only after hours (observed). Turns of one project share that folder and do not all have the same tools.
20. **MVC-FR-MZOK** The list of tools that the CLI gives to the model does not name a served tool (observed). The launch therefore adds the fixed text of the contract surface to the instruction of a turn that attaches the served tools (`../tools/EAC-execute-agent-cli.md` EAC-FR-ALXY).
21. **MVC-FR-IDBL** The CLI cancels a call of an MCP tool after 60 seconds, whatever `tool_timeout_sec` says (observed). The limit is fixed in the CLI. The longest served call of this vendor is therefore 60 seconds (per `../tools/EAC-execute-agent-cli.md` EAC-FR-OPPF).
22. **MVC-FR-ZGCL** This vendor has no milestone reminder.
    - *Why:* The CLI reads a hook only from a file in its home, in the project, or in a system directory, and no argument and no variable carries one.
23. **MVC-FR-UKQP** The envelope is read from the last history entry of `type` `message` with `role` `assistant` that the session of the run wrote and whose `outcome.type` is not `discarded`. The text is that of its `text` blocks, joined with one blank line, and the envelope is read from it on the terms of `../tools/EAC-execute-agent-cli.md` EAC-FR-PWXD. No other entry is read for an envelope.
24. **MVC-FR-IWES** A stream with no such entry, or one whose text is not a well-formed envelope, is a protocol failure.
25. **MVC-FR-RCRE** The CLI takes no answer schema, so no part of the CLI validates the envelope. The task document states the contract to the agent (`../tools/EAC-execute-agent-cli.md` EAC-FR-35).
26. **MVC-FR-UFGL** A line that is not a JSON object, and an entry of an unknown `type`, are ignored for the answer.
27. **MVC-FR-JSBD** The stream holds the entries of the session of the run alone. A subagent appears only as the call that started it (observed).
28. **MVC-FR-KVLG** Each launch carries `--output-dir /home/agent/.vibe/synthesis-reports/<id>`, where `<id>` is an identifier that the executor made for that launch alone. The CLI writes `export.json` there on every end of a run that its argument parser accepted.
29. **MVC-FR-PKER** The usage of a turn is the sum of `usage` and of each `subagents[].usage` of the report: `input_tokens` and `output_tokens`. A report with no `usage` gives a null usage.
    - *Why:* `usage` does not include the tokens of a subagent (observed).
30. **MVC-FR-CIRT** The money of a turn is the sum of `cost_usd` and of each `subagents[].cost_usd`. A sum of zero gives null.
    - *Why:* The CLI reports `0.0` for a model whose price it does not know.
31. **MVC-FR-VPPY** The failure message of a run is `error.message` of its report. Where no report was read, it is the text after `Error: ` in the last line of stderr that starts so. Where neither is there, it is null.
32. **MVC-FR-FSXY** The exit statuses are those of the contract surface. The executor classifies a non-zero status no more finely.
33. **MVC-FR-PRUU** This vendor declares no final event. The CLI ends by itself, also while a background process of the agent still runs (observed).
34. **MVC-FR-STWR** stderr holds warnings and the error line of a failed run, which starts with `Error: `. Nothing on it is read for an answer.
35. **MVC-FR-BFCD** Each line is readable as one thing the agent did, with the activity vocabulary of the contract surface. The CLI writes an entry one time, when it is complete. Nothing in this reading decides an outcome, and an entry outside the vocabulary is reported as unread.
36. **MVC-FR-FIUS** An entry of `type` `effect` is one call that starts and ends at once. Its id is the entry `id`.
37. **MVC-FR-IRSG** A call of `detail.kind` `shell` is marked `shell`. Its command is `detail.input.command`, and its title is `detail.input.description` where the agent gave one. The stream holds no exit status. The call failed where `state.status` is `failed` or `state.display.success` is false (observed for a non-zero status).
38. **MVC-FR-YKSE** A call of a milestone tool of `../tools/MLT-milestone-tool.md`, and a call of the tool search `search_tool_functions`, is marked `protocol`.
39. **MVC-FR-ORGL** A headless run offers no tool that asks a person and none that moves the session to another folder (observed). The launch therefore disables no tool.
40. **MVC-FR-FJDJ** One shell command of the agent runs for 120 seconds by default and at most 300 seconds. The agent starts a longer command as a background process of the CLI. No setting changes this limit.
41. **MVC-FR-TDKN** No option outside this grammar is generated. `--continue`, `--workdir`, `--worktree`, `--add-dir`, `--agent`, `--max-turns`, `--max-price`, `--max-tokens`, `--time-limit`, `--enabled-tools`, `--disabled-tools`, `--prompt-file`, `--system-prompt-file`, and `--agent-socket` are absent.
42. **MVC-FR-AERK** An ignored acceptance test runs the version that the agent image pins, through the executor, Docker, and the tool server of the application, against a stand-in for the Mistral API. It proves the undocumented variables, each kind of served call, the report, and a resumed session. `task uat:mistral-vibe` runs it (per `TSK-taskfile.md`), and an upgrade of the CLI runs it first.

## Contract surface

This spec exposes no operation and registers nothing. Its product is the grammar below, which the Mistral Vibe adapter of `../core/IMA-implementation-agents.md` transcribes.

### The observed version and environment

| Fact | Value |
|---|---|
| CLI | Mistral Vibe |
| Observed version | `3.2.9`, reported as `vibe 3.2.9` |
| Package | `mistral-vibe` on PyPI |
| Invoked as | the image entrypoint `vibe`, per `AVI-agent-vendor-images.md` AVI-FR-04 |
| Network | required: the CLI reaches `api.mistral.ai` |

### Sources

Each one was read on **2026-12-27**. A requirement that rests on a run against the observed version says "(observed)". Those runs used a local stand-in for the Mistral API, so the behavior of the Mistral API itself rests on the vendor documentation.

| Source | Place | Standing |
|---|---|---|
| Runs of `3.2.9` in Debian 13 | the installed program | primary, observed version |
| `vibe --help`, `vibe config schema` | the installed program | primary, observed version |
| Programmatic mode | `docs/programmatic-mode.md` of `https://github.com/mistralai/mistral-vibe` | vendor documentation |
| Configuration reference | `https://docs.mistral.ai/vibe/code/cli/configuration-reference` | vendor documentation |
| API keys | `https://docs.mistral.ai/vibe/code/cli/api-keys-profiles` | vendor documentation |
| Source code of the CLI, the entry models, and the model table | `https://github.com/mistralai/mistral-vibe` | vendor source code |
| Models | `https://docs.mistral.ai/models` | vendor documentation |

### The argument vector of a fresh turn

```
-p
--output streaming
--auto-approve
--trust
--session-id <session_id>
--output-dir /home/agent/.vibe/synthesis-reports/<id>
--model <model_id>            # only when a model resolved
--thinking <effort_id>        # only when an effort resolved
```

### The argument vector of a resumed turn

```
-p
--output streaming
--auto-approve
--trust
--resume <session_id>
--output-dir /home/agent/.vibe/synthesis-reports/<id>
```

### The stdin payload

The serialized `AgentTaskRequest` as UTF-8 JSON, and nothing else. stdin is closed once the payload is written. The CLI accepts at most 1 MiB.

### The variables

| Variable | Value | Present |
|---|---|---|
| `MISTRAL_API_KEY` | the API key, masked in each record | every launch |
| `VIBE_HOME` | `/home/agent/.vibe` | every launch |
| `VIBE_ENABLE_TELEMETRY` | `false` | every launch |
| `VIBE_ENABLE_UPDATE_CHECKS` | `false` | every launch |
| `VIBE_ENABLE_CONNECTORS` | `false` | every launch |
| `VIBE_SESSION_LOGGING__GENERATE_TITLES` | `false` | every launch |
| `VIBE_MODELS` | a JSON list with `name`, `provider` `mistral`, and `alias` for each model of the model table, where `alias` equals `name` | every launch |
| `VIBE_MCP_SERVERS` | the document below | only when the launch attaches the served tools |

```
[{
  "name": "synthesis",
  "transport": "http",
  "url": "<endpoint-url>",
  "api_key_env": "SYNTHESIS_MCP_TOKEN",
  "api_key_header": "Authorization",
  "api_key_format": "Bearer {token}",
  "tool_timeout_sec": <seconds>,          // only when the launch attaches the author tools
  "prompt": "<server-purpose>"
}]
```

`<endpoint-url>` is the URL of `../tools/EAC-execute-agent-cli.md` EAC-FR-PSOV with the query of MVC-FR-EIOZ. `<server-purpose>` is this fixed text, which the CLI shows to the model when a tool search finds the server: *"Tools of Synthesis, the application that runs this turn: milestones, messages and questions to the author, decisions, and pull requests."*

### The text about the served tools

```
## How to call the tools of Synthesis

The tools of the `synthesis` server are in your tool set, although the list of your direct tools does not show them. Call each one from `run_typescript`, as `tools.mcp_synthesis.<name>`. For example:

async function main() { return await tools.mcp_synthesis.read_milestones({}); }

`search_tool_functions` with the mode `details` and the function `mcp_synthesis.<name>` gives the arguments of a tool. Report your milestones with `update_milestones`, not with your own `todo` tool. The author sees only the first one.
```

### The stdout stream

One JSON object for each line. Each one is one complete history entry, with `id`, `sessionId`, `turnId`, `createdAt`, `updatedAt`, and `type`.

| `type` | Fields read | What a reader sees |
|---|---|---|
| `message`, `role` `user` | `sessionId` | the turn beginning |
| `message`, `role` `assistant` | `content[].text`, `outcome.type` | what the agent wrote |
| `reasoning` | `text` | the agent's thinking |
| `effect` | `detail.kind`, `detail.toolName`, `detail.input`, `state` | a call, by the table below |
| `notice` | `level`, `message` | a diagnostic, or an error where `level` is `error` |
| `checkpoint` | `kind`, `message` | a diagnostic |
| `callback` | `title` | a diagnostic |
| `agent_result` | `agentPath`, `outcome`, `message` | how a subagent ended |

| `detail.kind` | Input read | What a reader sees |
|---|---|---|
| `shell` | `command`, `description` | a shell command and its result |
| `file_edit` | `filePath` | an edit, with `state.output.occurrences[]` (`startLine`, `oldText`, `newText`) as its change |
| `file_write` | `filePath`, `content` | a written file |
| `file_read` | `filePath` | a read file |
| `file_search` | `pattern` | a search |
| `web_search`, `web_fetch` | `query`, `url` | a web call |
| `subagent` | `task`, `agent` | a subagent that started |
| `process` | the whole input | a background process |
| `tool` and each other kind | the whole input | the tool |

`state.status` is `completed`, `failed`, `cancelled`, or `skipped`. A failed call carries `state.error.message`. The text of a result is `state.outputText`, or `state.output` where that text is empty.

### The report

`export.json` is one JSON object. The fields read:

| Field | Meaning |
|---|---|
| `usage.input_tokens`, `usage.output_tokens` | the tokens of the main agent in this run alone, also for a resumed session |
| `cost_usd` | the cost that the CLI calculated, `0.0` where it knows no price |
| `subagents[].usage`, `subagents[].cost_usd` | the same for each subagent |
| `error.message` | why the run failed, or a null `error` |

The directory also holds a copy of the session. Nothing reads it.

### Exit statuses

| Status | Meaning |
|---|---|
| `0` | the agent finished |
| `1` | the run could not start as asked: a usage error, a configuration error, or a refused API key |
| `2` | the Mistral API or the runtime failed |
| `3` | the agent stopped without finishing: a limit, a deadline, a termination, or a refusal of the model |

### Models

| Model | Label | Levels | Default level |
|---|---|---|---|
| `mistral-large-4-0` | Mistral Large 4 | `low`, `medium`, `high` | `high` |
| `mistral-5-flash` | Mistral 5 Flash | `low`, `high`, `max` | `high` |

### Thinking levels

| Identifier | Label |
|---|---|
| `low` | Low |
| `medium` | Medium |
| `high` | High |
| `max` | Max |

## Non-functional requirements

- This spec is self-contained. It holds no statement whose truth depends on another vendor.
- Both argument vectors are derivable from this spec without a run, so a test can assert them exactly.
- `VIBE_MCP_SERVERS` and `VIBE_MODELS` rest on the rule of the vendor that a `VIBE_` variable overrides each configuration field. The vendor documentation gives no example for these two fields, so the acceptance test of MVC-FR-AERK observes both.
- A question to the author that a call of 60 seconds cannot hold does not get lost: the run stops with the question, and `--resume` continues the session with the answer (`../tools/ESU-escalate-to-user-tool.md`). A call of a pull request tool that needs more time tells the agent that its work goes on (`../tools/EAC-execute-agent-cli.md` EAC-FR-PAFB).
- The vendor does not document if a run with an API key uses the Vibe allowance of a plan or its API allowance.
