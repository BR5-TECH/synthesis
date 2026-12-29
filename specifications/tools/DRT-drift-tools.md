# Drift tools

**Spec code:** `DRT`
**HLD:** FA-14, FA-22

## Intent
The tools with which the default agent answers the question "is this still true?". It starts a drift check with a request in its own words, reads the structured result, and changes a proposed answer after a talk with the author. The check runs in the background with a coding agent (per `../core/DRF-drift-checks.md`), so the agent that talks never reads the source code itself. The agent decides no difference.

## Functional requirements
1. **DRT-FR-OTWM** The set is three `rig` portable tools that conform to `TLC-tool-conventions.md`: `check_drift`, `read_drift`, and `revise_drift`. `read_drift` is read-only. Each description and each parameter schema is the fixed text of the contract surface.
2. **DRT-FR-DDAA** The set is attached to a turn on the surface `floor` alone (per `../ai/CVL-conversation-loop.md` CVL-FR-ETSC). `check_drift` and `revise_drift` are not attached to an advisor turn (per CVL-FR-HNGB) or to a sub-agent.
3. **DRT-FR-JIYT** `check_drift` works only in a turn that a message of the author started. In each other turn, such as one for an event or for the end of a check, it is the **not allowed** refusal.
4. **DRT-FR-BDKA** `check_drift` takes a `request`, or the id of an earlier check in `continues`, or both. It calls `start_drift_check` with the cause `agent`. It needs no confirmation of the author.
   - *Why:* a check changes nothing, and the author asked for it in the message that started the turn.
5. **DRT-FR-QCTB** `check_drift` does not end the turn and does not wait for the check. It returns the id of the check, its place in the queue, and the agent, the model, and the effort that do the work. The agent then tells the author what it checks.
6. **DRT-FR-FHKP** A valid call adds the check as a card to the comment of the agent. The card shows the progress of the check, and after its end the counts of the three kinds with **Start** (per `../ui/DCC-decision-cards.md` DCC-FR-LSPZ).
7. **DRT-FR-DOZK** `read_drift` with no argument returns the checks of the project, newest first, with their counts and the parts that are left, and how many specifications were never checked or changed since their last check. With `changed` it also names these specifications, at most 200.
8. **DRT-FR-GQMH** `read_drift` with a check id returns the check, its parts, and its differences without their edits. With a difference id it returns that difference in full.
9. **DRT-FR-VPGK** `revise_drift` replaces the statement, one of the two answers, or the recommendation of one open difference, after the author asked for it. It decides nothing. In a turn that no message of the author started, it is the **not allowed** refusal. The page shows the new text.
10. **DRT-FR-NVXD** An edit of a revised answer follows `../core/DRF-drift-checks.md` DRF-FR-YBXV against the HLD file of the active worktree. One that does not match is the **bad edit** refusal, which names the edit.
11. **DRT-FR-LEVA** Each call logs its tool name, its outcome, and its duration. No record holds a request or a text.

## Contract surface

### The descriptions
> `check_drift`: Start a drift check: a coding agent compares the HLD, the specifications, and the code, and finds where they do not agree. Use it when the author asks if the design is still true, what moved away, or if something is really built. Write the request in plain words: what to compare, what to leave out, and what the author suspects. A check gives at most 100 differences, starts with what can do the most harm, and remembers what it did not check: give its id in `continues` to go on. It runs in the background and changes nothing. You get a message when it ends. For a question that the HLD and the specifications answer alone, read them yourself.

> `read_drift`: Read the drift checks of the project: with no argument, what was checked, what is left, and what changed since then. With a check id, its differences. With a difference id, its sides, its two answers, and what follows from each. Use it before you answer a question of the author about a difference.

> `revise_drift`: Change the text of one open difference after the author asked for it: its statement, one of its two answers with the HLD edits or the work that follow from it, or your recommendation. It decides nothing: the author sees the new text on the page and decides there.

### Arguments
- `check_drift`: `{ request?: string, continues?: string }`.
- `read_drift`: `{ check_id?: string, difference_id?: string, changed?: boolean }`.
- `revise_drift`: `{ check_id: string, difference_id: string, statement?: string, answer?: { key: "design" | "built", label: string, consequence: string, edits?: HldEdit[], work?: string }, recommended?: { answer: "design" | "built", reason: string } }`, `HldEdit` as `../core/DRF-drift-checks.md` defines it.

### Output
Data per TLC-FR-08. `check_drift` returns `{ started: true, check_id, waits_behind: integer, agent, model, effort }`. `read_drift` returns `{ checks: DriftCheckSummary[], never: integer, changed: integer, paths?: string[] }`, a `DriftCheck` without its edits, or one `Difference`. `revise_drift` returns `{ revised: true }`.

### Refusals
**no open project**, **not allowed**, **bad request**, **unknown check**, **unknown difference**, **nothing left**, **no agent** (with the cause and the setting that repairs it), **already decided**, **bad edit**.

### Side effects
`check_drift` makes one check and one queued run. `revise_drift` changes one open difference. `read_drift` has none.

## Non-functional requirements
- The tools hold no rule of their own. Each one calls the operation of `../core/DRF-drift-checks.md`.
