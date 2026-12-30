# Run steering

**Spec code:** `RST`

## Intent
Steering lets the author talk to the agent while a turn of an implementation run is live, without a pause and without waiting for the agent to escalate. The author writes a message and chooses, for each message, how it reaches the agent: **interrupt** stops what the agent does now and gives it the message at once in the same session, so it keeps its context and changes course; **after step** waits until the agent ends its current prompt and gives it the message as the next prompt. Every message is kept on the run in a steering log, and later turns of the run receive the delivered messages, so a direction the author gave is not lost when a fresh review turn starts. Steering is available for turns that run on a protocol agent backend (per `PAB-protocol-agent-backends.md`), because those protocols keep a session open that accepts a new prompt. Out of scope: steering a turn that runs on a coding-agent CLI, whose pinned protocol reads its task once on stdin (per `../infra/CCP-claude-code-cli-protocol.md` CCP-FR-23); and answering an escalation, which `GXD-graduation-execution.md` owns.

## Functional requirements
1. **RST-FR-MWAE** `steer_graduation_turn(run_id, text, mode)` adds one entry to the run's **steering log** and returns it. `mode` is `interrupt` or `after_step`. The text is trimmed, is not empty, and holds at most 8000 characters. Otherwise the command returns `text_empty` or `text_too_long` and records nothing.
2. **RST-FR-BXLC** A run is **steerable** while a turn of it is live and that turn runs on a protocol agent backend, or on a CLI with the author tools (RST-FR-PPUU). A command against a run with no live turn returns `no_live_turn`, and against a live turn that is not steerable returns `steering_unsupported`. Neither records anything.
2. **RST-FR-PPUU** A live turn on a CLI is steerable from the moment its launch attaches the author tools (per `../tools/EAC-execute-agent-cli.md` EAC-FR-KQQR). A launch that attaches none stays not steerable. Its entries are delivered when the agent reads them through `read_author_messages` (per `../tools/RAM-read-author-messages-tool.md` RAM-FR-HVHK), in both modes, and not by the executor.
2. **RST-FR-ANKF** A delivery through `read_author_messages` gives no `steering` activity (RST-FR-SXBO). The steering log records it, and `graduation-steering-changed` is emitted for each delivered entry (RST-FR-NUZP).
2. **RST-FR-GQSE** Each entry has a **sender**, `by`: `author` or `maintainer`. The command of the author writes `author`. In-process `steer_from_maintainer(run_id, text, mode)` writes `maintainer`, on the terms of RST-FR-MWAE and RST-FR-BXLC, only for a `work` or `merge_work` turn (per `MNT-maintainer.md` MNT-FR-BBBF), and only while the run waits for no answer and no permission of the author (MNT-FR-ZDRT). A stored entry with no `by` reads `author`.
2. **RST-FR-SDEN** A restart of a turn by the Maintainer (per `GRD-graduation.md` GRD-FR-JSKF) adds one entry of the sender `maintainer` that is `delivered` from the start, with the turn kind and the pass of the restarted turn.
3. **RST-FR-ODKU** An entry holds an `id`, the text, the mode, the sender, the `state`, the turn kind and the pass of the turn it was given to, the time it was submitted, and the time it was delivered or null.
4. **RST-FR-TIYN** The states are `queued`, `delivered`, `withdrawn`, and `undelivered`. A new entry is `queued`. The executor sets `delivered` when it sends the message to the agent, and the application sets it for an entry that the next work turn carries (RST-FR-KCPL). No other transition exists, and a `delivered`, `withdrawn`, or `undelivered` entry never changes again.
5. **RST-FR-HQZO** The executor delivers an `interrupt` entry at once: it stops the agent's live prompt and sends the message as a new prompt in the same session (per `../tools/EAP-execute-acp-agent.md` EAP-FR-VAPX and `../tools/EAA-execute-a2a-agent.md` EAA-FR-EJYQ).
6. **RST-FR-GFPS** The executor delivers `after_step` entries when the agent's live prompt ends normally, one prompt per entry, in the order they were submitted (per `../tools/EAP-execute-acp-agent.md` EAP-FR-IQKG and `../tools/EAA-execute-a2a-agent.md` EAA-FR-RYPM). The turn's answer is the answer of its last prompt.
7. **RST-FR-ZNEV** Two `interrupt` entries that arrive while the first is not yet delivered are sent as two prompts in submission order. An `interrupt` entry that arrives while `after_step` entries wait is delivered first.
8. **RST-FR-WQFY** `withdraw_graduation_steering(run_id, steering_id)` sets a `queued` entry to `withdrawn` and returns the entry. An entry in any other state returns `not_queued` and is not changed. An unknown id returns `not_found`.
9. **RST-FR-KCPL** When a turn ends with `queued` entries, and when the run is paused, every such entry becomes `undelivered`. An entry of the author to a review turn of a run that can update becomes `delivered` at that end instead (`RBU-run-branch-update.md` RBU-FR-TRVF).
10. **RST-FR-VYNG** The steering log is part of the run record, is written durably before each command returns, and is append-only apart from the state transitions of RST-FR-TIYN. It ends when the run ends.
11. **RST-FR-ADRQ** Every turn of the run carries the delivered entries in its structured input as `author_steering`, each with its text, its sender, the turn kind, and the pass, in delivery order. Entries in any other state are not carried, and a review turn gets no entry of the sender `maintainer`. The field counts in the input limit of `../tools/EAC-execute-agent-cli.md` EAC-FR-08.
12. **RST-FR-NUZP** Each change of an entry emits the event `graduation-steering-changed` with `{ runId, steeringId, state }`, in the camelCase of every other application event. The event holds no text.
13. **RST-FR-SXBO** The executor gives one `steering` activity when it delivers an entry, with the mode and the first 200 characters of the text as its summary.
14. **RST-FR-RJIM** Each command emits one `ai` domain log record that names the run id, the entry id, the mode, and the outcome code. It holds no text.

## Contract surface
Names match `../ui/RSG-run-steering.md` byte-for-byte.

```
SteeringEntry {
  id:            string,
  text:          string,
  mode:          "interrupt" | "after_step",
  by:            "author" | "maintainer",
  state:         "queued" | "delivered" | "withdrawn" | "undelivered",
  turn_kind:     "work" | "review" | "merge_work" | "merge_review",
  pass:          number,
  submitted_at:  timestamp,
  delivered_at:  timestamp | null,
}
```

The run record of `GRD-graduation.md` carries `steering: SteeringEntry[]` and `live_turn: LiveTurn | null`:

```
LiveTurn {
  turn_kind:  "work" | "review" | "merge_work" | "merge_review",
  backend:    { kind: "cli", vendor: string }
            | { kind: "protocol", backend_id: string, name: string,
                protocol: "a2a" | "acp", transport: string },
  steerable:  bool,
}
```

### Tauri commands
- `"steer graduation turn"` → `steer_graduation_turn(run_id, text, mode)` → `SteeringEntry`, or `text_empty`, `text_too_long`, `no_live_turn`, `steering_unsupported`, `run_not_found`.
- `"withdraw graduation steering"` → `withdraw_graduation_steering(run_id, steering_id)` → `SteeringEntry`, or `not_queued`, `not_found`, `run_not_found`.

### Events
- `graduation-steering-changed` → `{ runId, steeringId, state }`.

## Non-functional requirements
- An `interrupt` entry reaches the agent within 2 seconds of the command on a reachable backend, apart from the time the agent takes to stop its prompt.
