# Drift tools

**Spec code:** `DRT`
**HLD:** FA-14, FA-22

## Intent
The tools with which the default agent answers the question "is this still true?". It compares the HLD and the features with the specifications itself, and reports what it found. For the code and the tests it starts a drift check with a request in its own words, which a coding agent does in the background (per `../core/DRF-drift-checks.md`), so the agent that talks never reads the source code itself. It reads each result, and changes a proposed answer after a talk with the author. The agent decides no difference.

## Functional requirements
1. **DRT-FR-OTWM** The set is four `rig` portable tools that conform to `TLC-tool-conventions.md`: `check_drift`, `report_drift`, `read_drift`, and `revise_drift`. `read_drift` is read-only. Each description and each parameter schema is the fixed text of the contract surface.
2. **DRT-FR-DDAA** The set is attached to a turn on the surface `floor` alone (per `../ai/CVL-conversation-loop.md` CVL-FR-ETSC). `check_drift`, `report_drift`, and `revise_drift` are not attached to an advisor turn (per CVL-FR-HNGB) or to a sub-agent.
3. **DRT-FR-JIYT** `check_drift` works only in a turn that a message of the author started. In each other turn, such as one for an event or for the end of a check, it is the **not allowed** refusal.
4. **DRT-FR-BDKA** `check_drift` takes a `request`, or the id of an earlier check in `continues`, or both. It calls `start_drift_check` with the cause `agent`. It needs no confirmation of the author. A check of the area `design` in `continues` is the **bad request** refusal, which says that the agent goes on with it itself through `report_drift`.
   - *Why:* a check changes nothing, and the author asked for it in the message that started the turn.
5. **DRT-FR-QCTB** `check_drift` does not end the turn and does not wait for the check. It returns the id of the check, its place in the queue, and the agent, the model, and the effort that do the work. The agent then tells the author what it checks.
6. **DRT-FR-FHKP** A valid call adds the check as a card to the comment of the agent. The card shows the progress of the check, and after its end the counts of the kinds with **Start** (per `../ui/DCC-decision-cards.md` DCC-FR-LSPZ).
6. **DRT-FR-MFZP** `report_drift` records a check of the area `design` through `report_drift_check` (per `../core/DRF-drift-checks.md` DRF-FR-CKDX). It returns the id of the check, the count of the stored differences, the count of the ones that were known already, each refused one with its problems, and the names in the parts that the project does not have. It does not end the turn. It works only in a turn that a message or an act of the author started, and is the **not allowed** refusal otherwise.
6. **DRT-FR-XCRM** The first valid call of a turn for a check adds the check as a card to the comment of the agent. The card shows its counts when the check has ended.
7. **DRT-FR-DOZK** `read_drift` with no argument returns the checks of the project, newest first, with their counts and the parts that are left, and how many specifications were never checked or changed since their last check. With `changed` it also names these specifications, at most 200.
7. **DRT-FR-OSWS** `read_drift` with no argument also returns `known`: the id, the question, and the state of each difference that is not settled, at most 200 (per `../core/DRF-drift-checks.md` DRF-FR-WIDF). So the default agent and its sub-agents report no difference twice.
8. **DRT-FR-GQMH** `read_drift` with a check id returns the check, its parts, and its differences without their edits. With a difference id it returns that difference in full.
9. **DRT-FR-VPGK** `revise_drift` replaces the statement, one of the two answers, or the recommendation of one open difference, after the author asked for it. It decides nothing. In a turn that no message of the author started, it is the **not allowed** refusal, except for a difference that is `rewriting` (per `../core/DRF-drift-checks.md` DRF-FR-KVRJ). The texts have the limits of `../core/DRF-drift-checks.md` DRF-FR-NZVF, and a `small` difference whose answer then edits the HLD is `your_call`. The page shows the new text.
10. **DRT-FR-NVXD** An edit of a revised answer follows `../core/DRF-drift-checks.md` DRF-FR-YBXV against the HLD file of the active worktree. One that does not match is the **bad edit** refusal, which names the edit.
11. **DRT-FR-LEVA** Each call logs its tool name, its outcome, and its duration. No record holds a request or a text.

## Contract surface

### The descriptions
> `check_drift`: Start a drift check of the code: a coding agent compares the HLD and the specifications with the code and the tests, and finds where they do not agree. Use it when the author asks if something is really built, if the code still does what the documents say, or for a check of everything. Write the request in plain words: what to compare, what to leave out, and what the author suspects. A check gives at most 100 differences, starts with what can do the most harm, and remembers what it did not check: give its id in `continues` to go on. It runs in the background and changes nothing. You get a message when it ends. The HLD and the features against the specifications are your own work: compare them yourself and use `report_drift`.

> `report_drift`: Record what you found when you compared the HLD and the features of the plan with the specifications: the parts that you compared, and each difference with a quote of each side, two answers, and your recommendation. The statement says what is true now, and for missing work it is the promise. Synthesis checks each quote against its file or its plan item, tells you which differences it refused and why, and shows the others to the author, who decides them. Call it after each group of parts, so that nothing is lost, and set `ended` on the last call. It changes no document.

> `read_drift`: Read the drift checks of the project: with no argument, what was checked, what is left, and what changed since then. With a check id, its differences. With a difference id, its sides, its two answers, and what follows from each. Use it before you answer a question of the author about a difference.

> `revise_drift`: Change the text of one open difference after the author asked for it: its statement, one of its two answers with the HLD edits or the work that follow from it, or your recommendation. It decides nothing: the author sees the new text on the page and decides there.

### Arguments
- `check_drift`: `{ request?: string, continues?: string }`.
- `report_drift`: `{ check_id?: string, request?: string, parts: { title, features: string[], specifications: string[], state: "checked" | "partly_checked" | "not_checked", why?: string }[], differences: DriftFinding[], planned?: integer, ended?: boolean }`, `DriftFinding` as the `drift_findings` document of `EAC-execute-agent-cli.md` holds it, with at most 20 in one call. Its kind is `old_text`, `missing_work`, or `your_call`, and the level of a side is `hld`, `feature`, or `specification`. It has no `minor`, because a side of the HLD or of a feature always speaks here.
- `read_drift`: `{ check_id?: string, difference_id?: string, changed?: boolean }`.
- `revise_drift`: `{ check_id: string, difference_id: string, statement?: string, answer?: { key: "design" | "built", label: string, consequence: string, edits?: HldEdit[], work?: string }, recommended?: { answer: "design" | "built", reason: string } }`, `HldEdit` as `../core/DRF-drift-checks.md` defines it.

### Output
Data per TLC-FR-08. `check_drift` returns `{ started: true, check_id, waits_behind: integer, agent, model, effort }`. `report_drift` returns `{ check_id, stored: integer, known: integer, refused: { index, problems: string[] }[], unknown: string[], left: integer }`. `read_drift` returns `{ checks: DriftCheckSummary[], never: integer, changed: integer, known: { id, question, state, behaviors? }[], paths?: string[] }`, a `DriftCheck` without its edits, or one `Difference`. `revise_drift` returns `{ revised: true }`.

### Refusals
**no open project**, **not allowed**, **bad request**, **unknown check**, **unknown difference**, **nothing left**, **no agent** (with the cause and the setting that repairs it), **already decided**, **bad edit**.

### Side effects
`check_drift` makes one check and one queued run. `report_drift` makes or extends one check. `revise_drift` changes one open difference. `read_drift` has none.

## Non-functional requirements
- The tools hold no rule of their own. Each one calls the operation of `../core/DRF-drift-checks.md`.
