# Run notes and follow-ups

**Spec code:** `RNF`

## Intent
A run agent finds things while it works that the author must know, but that are no question: an unrelated defect, a test it skipped, a risk in the code next to the change. It also finds work that is out of the scope of its task. The agent records the first kind as an **agent note** through `../tools/NAT-notify-author-tool.md`, and proposes the second kind as a **follow-up** through `../tools/PFU-propose-follow-up-tool.md`. Neither stops the run. This module keeps both on the run record, lets the author acknowledge a note or make a draft from it, and lets the author accept or dismiss a follow-up. A note can describe work that the agent did not propose, so the author decides which note becomes a draft. An accepted follow-up becomes a draft. In the Factory, the draft of a note or of a follow-up is also an unpublished change request of the run's feature, so the work is planned the same way as other work. Out of scope: how the run surface shows them (`../ui/GRU-graduation-runs.md`) and how the decision inbox lists them (`DIB-decision-inbox.md`).

## Functional requirements
1. **RNF-FR-HEJN** The run record carries `agent_notes` and `follow_ups` (per `GRD-graduation.md` GRD-FR-GGNZ). Each is an append-only list in the order of arrival. A stored run without them reads two empty lists.
2. **RNF-FR-MJFJ** An accepted call of `notify_author` appends one `AgentNote` with a new id, the level, the text, the turn kind, the pass, the instant, and the state `new`. An accepted call of `propose_follow_up` appends one `FollowUp` with a new id, the kind, the title, the description, the reason, the turn kind, the pass, the instant, and the state `proposed`.
3. **RNF-FR-HNES** The ids are `n1`, `n2`, … for notes and `f1`, `f2`, … for follow-ups, in the order of arrival in the run. An id is never reused in the run.
4. **RNF-FR-MGHE** A note or a follow-up is written to the run record durably before the tool answers the agent. A write that the loop makes later for the same run keeps every note and follow-up and every state change of them.
5. **RNF-FR-TJVW** One turn appends at most 20 notes and at most 10 follow-ups. A call past a limit is refused by the tool (per `../tools/NAT-notify-author-tool.md` NAT-FR-WOXR, `../tools/PFU-propose-follow-up-tool.md` PFU-FR-OBWT) and appends nothing.
6. **RNF-FR-SNBO** `acknowledge_agent_note(run_id, note_id)` moves a note from `new` to `acknowledged`, records the instant, and returns the run. A note that is `acknowledged` already is returned unchanged. An unknown note is refused with `unknown_note`, and an unknown run with `run_not_found`.
6. **RNF-FR-QDWK** `create_note_draft(run_id, note_id)` makes one draft from a note in either state, and returns the run. A note that has a `draft_id` is refused with `note_has_draft`, an unknown note with `unknown_note`, and an unknown run with `run_not_found`. A refusal changes nothing. Two requests at the same time for one note make one draft.
6. **RNF-FR-YTJE** The draft of a note is created in the root of the drafts folder, through `DRS-draft-storage.md`. Its prompt is the text of the note, and it follows the run (DRS-FR-MUWV). The note records the `draft_id`, and a note in the state `new` moves to `acknowledged` with the instant, in the same write.
6. **RNF-FR-LKPZ** The name of the draft of a note is the first line of the note that has text, without the spaces around it. A line of more than 80 characters is cut at the last space inside that limit, or at the limit where it has no space there. A name holds at most 200 bytes.
6. **RNF-FR-VCXB** The draft of a note becomes a change request of the run's feature on the terms of RNF-FR-GWOJ, and the note records the `change_request_feature_id`. A draft that cannot be created, and a change request that cannot be recorded, follow RNF-FR-ALUP: the first refuses the request and leaves the note as it was, and the second keeps the draft.
7. **RNF-FR-DWOT** `decide_follow_up(run_id, follow_up_id, decision)` takes the decision `accept` or `dismiss` for a follow-up in the state `proposed`, and returns the run. A follow-up in another state is refused with `follow_up_decided`, an unknown one with `unknown_follow_up`, and an unknown run with `run_not_found`. A refusal changes nothing.
8. **RNF-FR-WOXR** `dismiss` moves the follow-up to `dismissed` and records the instant. It creates nothing.
9. **RNF-FR-OBWT** `accept` creates one draft in the root of the drafts folder, through `DRS-draft-storage.md`, with the title of the follow-up as its name and its description as its prompt. The follow-up moves to `accepted`, records the instant and the `draft_id`, in the same write.
10. **RNF-FR-GWOJ** Where the run belongs to a Factory item whose plan places it under a feature (per `FOR-factory-orchestrator.md`), `accept` also records the new draft as an unpublished change request of that feature through `record_unpublished_change_request` (FOR-FR-KZHC), and the follow-up records the feature id as `change_request_feature_id`. Where the run belongs to no such item, the draft is the whole result.
11. **RNF-FR-ALUP** A draft that cannot be created refuses the accept with the typed error of the draft storage, and the follow-up stays `proposed`. A change request that cannot be recorded after the draft was created keeps the draft and the `accepted` state, and logs one `WARN` record.
12. **RNF-FR-BTXR** The three commands are accepted in every run state, a terminal state included, because a note and a follow-up outlive the run that made them.
13. **RNF-FR-ZODV** Each command and each appended note or follow-up logs one record with the run id, the id of the note or follow-up, the level or the kind, and the outcome. No record holds a text, a title, a description, or a reason.
14. **RNF-FR-OEPU** Each change emits `"graduation run changed"` for the run, so the run surface and the decision inbox read it again (per `DIB-decision-inbox.md` DIB-FR-YWOK).

## Contract surface

### Tauri commands
- `"acknowledge agent note"` → `acknowledge_agent_note(run_id, note_id)` → `GraduationRun`, or `unknown_note`, `run_not_found` (RNF-FR-SNBO).
- `"create note draft"` → `create_note_draft(run_id, note_id)` → `GraduationRun`, or `unknown_note`, `note_has_draft`, `run_not_found`, and the typed errors of the draft storage (RNF-FR-QDWK, RNF-FR-VCXB).
- `"decide follow up"` → `decide_follow_up(run_id, follow_up_id, decision)` → `GraduationRun`, or `unknown_follow_up`, `follow_up_decided`, `run_not_found`, and the typed errors of the draft storage (RNF-FR-DWOT, RNF-FR-ALUP).

### Internal (Rust API)
- `record_agent_note(run_id, level, text, turn_kind, pass)` → `AgentNote`, called by `../tools/NAT-notify-author-tool.md` through the author desk.
- `record_follow_up(run_id, kind, title, description, reason, turn_kind, pass)` → `FollowUp`, called by `../tools/PFU-propose-follow-up-tool.md` through the author desk.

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
  draft_id?,                // the draft made from the note (RNF-FR-YTJE)
  change_request_feature_id? // the feature the draft is a change request of (RNF-FR-VCXB)
}

FollowUp {
  id,                       // "f1", "f2", … (RNF-FR-HNES)
  kind,                     // "task" | "defect"
  title,                    // at most 120 characters
  description,              // at most 4000 characters
  reason,                   // at most 1000 characters
  turn_kind,
  pass,
  at,
  state,                    // "proposed" | "accepted" | "dismissed"
  decided_at?,
  draft_id?,                // accepted alone (RNF-FR-OBWT)
  change_request_feature_id? // the feature the draft is a change request of (RNF-FR-GWOJ)
}

FollowUpDecision = "accept" | "dismiss"
```

## Non-functional requirements
- The commands read and write the run record on this machine and make no network request.
- A note and a follow-up are text of an agent, and every surface renders them as escaped text.
