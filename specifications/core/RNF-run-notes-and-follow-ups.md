# Run notes and follow-ups

**Spec code:** `RNF`

## Intent
A run agent finds things while it works that the author must know, but that are no question: an unrelated defect, a test it skipped, a risk in the code next to the change. It also finds work that is out of the scope of its task. The agent records the first kind as an **agent note** through `../tools/NAT-notify-author-tool.md`, and proposes the second kind as a **follow-up** through `../tools/PFU-propose-follow-up-tool.md`. Neither stops the run. This module keeps both on the run record, lets the author acknowledge a note or make a task from it, and lets the author accept or dismiss a follow-up. A note can describe work that the agent did not propose, so the author decides which note becomes a task. An accepted follow-up becomes a task. In the Factory, the task of a note or of a follow-up is also an unpublished task of the run's feature, so the work is planned the same way as other work. Out of scope: how the run surface shows them (`../ui/GRU-graduation-runs.md`) and how the decision inbox lists them (`DIB-decision-inbox.md`).

## Functional requirements
1. **RNF-FR-HEJN** The run record carries `agent_notes` and `follow_ups` (per `GRD-graduation.md` GRD-FR-GGNZ). Each is an append-only list in the order of arrival. A stored run without them reads two empty lists.
2. **RNF-FR-MJFJ** An accepted call of `notify_author` appends one `AgentNote` with a new id, the level, the text, the turn kind, the pass, the instant, and the state `new`. An accepted call of `propose_follow_up` appends one `FollowUp` with a new id, the kind, the title, the description, the reason, the turn kind, the pass, the instant, and the state `proposed`.
3. **RNF-FR-HNES** The ids are `n1`, `n2`, … for notes and `f1`, `f2`, … for follow-ups, in the order of arrival in the run. An id is never reused in the run.
4. **RNF-FR-MGHE** A note or a follow-up is written to the run record durably before the tool answers the agent. A write that the loop makes later for the same run keeps every note and follow-up and every state change of them.
5. **RNF-FR-TJVW** One turn appends at most 20 notes and at most 10 follow-ups. A call past a limit is refused by the tool (per `../tools/NAT-notify-author-tool.md` NAT-FR-WOXR, `../tools/PFU-propose-follow-up-tool.md` PFU-FR-OBWT) and appends nothing.
6. **RNF-FR-SNBO** `acknowledge_agent_note(run_id, note_id)` moves a note from `new` to `acknowledged`, records the instant, and returns the run. A note that is `acknowledged` already is returned unchanged. An unknown note is refused with `unknown_note`, and an unknown run with `run_not_found`.
6. **RNF-FR-QDWK** `create_note_task(run_id, note_id)` makes one task from a note in either state, and returns the run. A note that has a `draftId` is refused with `note_has_task`, an unknown note with `unknown_note`, and an unknown run with `run_not_found`. A refusal changes nothing. Two requests at the same time for one note make one task.
6. **RNF-FR-YTJE** The task of a note is created in the root of the tasks folder, through `DRS-task-storage.md`. Its prompt is the text of the note, and it follows the run (DRS-FR-MUWV). The note records the `draftId`, and a note in the state `new` moves to `acknowledged` with the instant, in the same write.
6. **RNF-FR-LKPZ** The name of the task of a note is the first line of the note that has text, without the spaces around it. A line of more than 80 characters is cut at the last space inside that limit, or at the limit where it has no space there. A name holds at most 200 bytes.
6. **RNF-FR-VCXB** The task of a note becomes a task of the run's feature on the terms of RNF-FR-GWOJ, and the note records the `changeRequestFeatureId`. A task that cannot be created, and one that the Factory cannot record, follow RNF-FR-ALUP: the first refuses the request and leaves the note as it was, and the second keeps the task.
7. **RNF-FR-DWOT** `decide_follow_up(run_id, follow_up_id, decision)` takes the decision `go`, `plan`, `accept`, or `dismiss` for a follow-up in the state `proposed`, and returns the run. A follow-up in another state is refused with `follow_up_decided`, less the case of RNF-FR-CZLT, an unknown one with `unknown_follow_up`, and an unknown run with `run_not_found`. A refusal changes nothing.
8. **RNF-FR-WOXR** `dismiss` moves the follow-up to `dismissed` and records the instant. It creates nothing.
9. **RNF-FR-OBWT** `accept` creates one task in the root of the tasks folder, through `DRS-task-storage.md`, with the title of the follow-up as its name and its description as its prompt. The follow-up moves to `accepted`, and records the instant and the `draftId`, in the same write.
9. **RNF-FR-UYGH** `plan` does what `accept` does, and then adds that one task to the plan through `go_feature_tasks` of `FOR-factory-orchestrator.md` (FOR-FR-GXWP), with no approval. `go` does the same with the approval. No other item of the feature changes.
9. **RNF-FR-CZLT** `plan` and `go` are refused with `no_feature` before any write where the run belongs to no Factory item under a feature. A failure after the accept returns its typed error, and what is done stays done. The same call again continues for an accepted follow-up whose task is not in the plan or not approved, and makes no second task.
10. **RNF-FR-GWOJ** Where the run belongs to a Factory item whose plan places it under a feature (per `FOR-factory-orchestrator.md`), `accept`, `plan`, and `go` also record the new task as an unpublished task of that feature through `record_unpublished_task` (FOR-FR-KZHC), and the follow-up records the feature id as `changeRequestFeatureId`. Where the run belongs to no such item, the task is the whole result.
10. **RNF-FR-MBVE** The record of RNF-FR-GWOJ gives the task an order: it waits for the item of the run that proposed it, unless that item is `merged` or `dropped`. The record and its order are one write. The task of a note (RNF-FR-VCXB) gets the same order.
    - *Why:* A follow-up builds on the work that found it, and the two runs change the same files.
11. **RNF-FR-ALUP** A task that cannot be created refuses the accept with the typed error of the task storage, and the follow-up stays `proposed`. A task that the Factory cannot record keeps the `accepted` state, and logs one `WARN` record.
11. **RNF-FR-KEUO** `revise_follow_up(run_id, follow_up_id, title, description)` replaces the title and the text of a follow-up in the state `proposed`, adds 1 to its `revision`, and returns the run. A follow-up in another state is refused with `follow_up_decided`. Only an agent that the author talks to calls it (per `../tools/FTL-factory-tools.md` FTL-FR-NQVI).
    - *Why:* the author can ask for a change of a follow-up before the decision. Nothing is accepted yet, so the change needs no decision of its own.
11. **RNF-FR-PXHC** A call of `decide_follow_up` can name the `revision` that the author read. Where the follow-up has another one, the call is refused with `follow_up_changed`, and changes nothing.
12. **RNF-FR-BTXR** The three commands are accepted in every run state, a terminal state included, because a note and a follow-up outlive the run that made them.
13. **RNF-FR-ZODV** Each command and each appended note or follow-up logs one record with the run id, the id of the note or follow-up, the level or the kind, and the outcome. No record holds a text, a title, a description, or a reason.
14. **RNF-FR-OEPU** Each change emits `"graduation run changed"` for the run, so the run surface and the decision inbox read it again (per `DIB-decision-inbox.md` DIB-FR-YWOK).

## Contract surface

### Tauri commands
- `"acknowledge agent note"` → `acknowledge_agent_note(run_id, note_id)` → `GraduationRun`, or `unknown_note`, `run_not_found` (RNF-FR-SNBO).
- `"create note task"` → `create_note_task(run_id, note_id)` → `GraduationRun`, or `unknown_note`, `note_has_task`, `run_not_found`, and the typed errors of the task storage (RNF-FR-QDWK, RNF-FR-VCXB).
- `"decide follow up"` → `decide_follow_up(run_id, follow_up_id, decision, revision?)` → `GraduationRun`, or `unknown_follow_up`, `follow_up_decided`, `follow_up_changed`, `run_not_found`, `no_feature`, and the typed errors of the task storage and of `FOR-factory-orchestrator.md` (RNF-FR-DWOT, RNF-FR-ALUP, RNF-FR-CZLT).

### Internal (Rust API)
- `record_agent_note(run_id, level, text, turn_kind, pass)` → `AgentNote`, called by `../tools/NAT-notify-author-tool.md` through the author desk.
- `record_follow_up(run_id, kind, title, description, reason, turn_kind, pass)` → `FollowUp`, called by `../tools/PFU-propose-follow-up-tool.md` through the author desk.
- `revise_follow_up(run_id, follow_up_id, title, description)` → `GraduationRun`, or `unknown_follow_up`, `follow_up_decided`, `run_not_found`. Called by `../tools/FTL-factory-tools.md` alone (RNF-FR-KEUO).

```
AgentNote {
  id,                       // "n1", "n2", … (RNF-FR-HNES)
  level,                    // "info" | "warning"
  text,                     // at most 2000 characters
  turn_kind,                // "work" | "review" | "merge_work" | "merge_review"
  pass,
  at,                       // RFC 3339 UTC
  state,                    // "new" | "acknowledged"
  acknowledged_at?,         // RFC 3339 UTC
  draftId?,                 // the task made from the note (RNF-FR-YTJE)
  changeRequestFeatureId?   // the feature of the task (RNF-FR-VCXB)
}

FollowUp {
  id,                       // "f1", "f2", … (RNF-FR-HNES)
  kind,                     // "task" | "defect"
  title,                    // at most 120 characters
  description,              // the task text that PFU-FR-TZKA makes
  revision,                 // integer, 0 at first (RNF-FR-KEUO)
  reason,                   // at most 1000 characters
  turn_kind,
  pass,
  at,
  state,                    // "proposed" | "accepted" | "dismissed"
  decided_at?,
  draftId?,                 // accepted alone (RNF-FR-OBWT)
  changeRequestFeatureId?   // the feature of the task (RNF-FR-GWOJ)
}

FollowUpDecision = "go" | "plan" | "accept" | "dismiss"
```

## Non-functional requirements
- The commands read and write the run record on this machine and make no network request.
- A note and a follow-up are text of an agent, and every surface renders them as escaped text.
