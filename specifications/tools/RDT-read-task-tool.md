# Read task tool

**Spec code:** `RDT`
**HLD:** KN-1

## Intent
The tool an agent reaches for once it knows which task it wants and needs what that task currently says. It takes a task id and returns that task's stable metadata together with the text of its **current live prompt** — the whole of it, or the range of lines the agent asks for — so that a search which named a task can be followed by reading it, and a prompt too large to hold in the agent's context can be read in parts. It is the retrieval half of the pair whose other half is `DST-task-search-tool.md`, exactly as `RFT-read-file-tool.md` is `SPS-specification-search-tool.md`'s: ranking tells an agent which planned work bears on a topic and this tool tells it what that work actually says, and an agent that can do both weighs a recommendation against the tasks already written rather than against their titles. It returns the **live** prompt and only that: the accepted history beside it is a record of versions the author settled and moved on from (`../core/DHS-task-history.md`), and an agent handed a superseded version would be reasoning about a task its author has already left behind. It is not a second `read_file`: a task is addressed by its id rather than by a path, because a task's position on disk is a fact about how tasks are filed rather than something a model should compose. Out of scope: discovering which task to ask for, which `DST-task-search-tool.md` answers; reading any version but the live one, which no argument here selects; reading a proposal's candidate, a review log, or a conversation log, none of which this tool reaches; and writing, editing, graduating, archiving, or deleting anything, this tool being read-only.

## Contract surface
One tool, conforming to `TLC-tool-conventions.md` in full, its output taking that spec's data-with-document shape for the reason RDT-FR-05 gives (per TLC-FR-08). It is attached to every conversational agent turn by `../ai/CVL-conversation-loop.md` (CVL-FR-08), and has no Tauri command, event, or frontend reach.

### The tool
`read_task` — a `rig` portable tool, constructed by its own constructor and attached by a caller that names it (per TLC-FR-19).

### The description
The fixed text the model reads (per TLC-FR-05):

> Read the text of a task: its current live prompt. Use this after `search_tasks` gives you a task ID, or when you already know that ID. Pass the task ID in `task_id`. The number of a plan issue and the id of a plan item are not task IDs: read those with `read_plan_issue`. It returns the task's stable metadata together with its full current prompt by default; pass `offset` and `limit` to read a range of lines instead, which is what you want for a prompt too large to be worth reading whole. A status of `graduated` means the task is implemented. Use the returned prompt path only as information, not as an argument to `read_file`. It never returns an accepted-history snapshot or another version, does not search for tasks, and changes nothing.

### Arguments
```
ReadTaskArgs {
  change_id: string,   // required
  offset:   integer?,  // optional; 0-based first line of the prompt, default 0
  limit:    integer?   // optional; line count, default the rest of the prompt
}
```

Their descriptions in the parameter schema (per TLC-FR-06):

- `task_id` — *"The task ID returned by `search_tasks` or otherwise already known. This is not a plan issue number, plan item ID, file path, prompt path, history-entry ID, or version selector."*
- `offset` — *"The first line of the prompt to return, counting from 0. Defaults to 0, the start of the prompt. Use it with `limit` to read part of a large prompt; an offset past the end of the prompt returns no text."*
- `limit` — *"How many lines to return, starting at `offset`. Defaults to the rest of the prompt. A value below 1 is treated as 1, and a value reaching past the end returns the lines that exist."*

### Output
```
ReadTaskOutput {
  change_id,     // the task's own id (DRS-FR-02), as it was resolved
  name,          // the task's current name
  status,        // the task's current TaskStatus (DRS-FR-03)
  prompt_path,   // task-relative path of the live prompt; informational (RDT-FR-09)
  content,       // the live prompt's text: whole, or the requested lines (RDT-FR-06)
  images?        // the image list of `content`, where it has an image (RDT-FR-IDKC)
}
```

### Refusals
- **no open project** — the shared refusal of `TLC-tool-conventions.md`: kind `NotFound`, not retryable.
- **blank task ID** — kind `InvalidArgs`, retryable: *"The task ID must name a task to read. Call again with the ID returned by `search_tasks`."*
- **unknown task ID** — kind `NotFound`, retryable: *"No task exists with that ID in the open project. Check the ID or search for the task again."*
- **inconsistent task** — kind `Other`, retryable: *"That task does not contain its required single live prompt, so it cannot be read. It must be resolved outside this tool before a later call can succeed."*
- **unreadable prompt** — kind `Other`, retryable: *"That task's prompt could not be read. It may not be text, or it may have changed since it was found."*

## Functional requirements
 1. **RDT-FR-01** The tool exists as a `rig` portable tool named `read_task` and conforms to `TLC-tool-conventions.md` in full — its name, description, parameter schema, output shape, refusal shape, logging, statelessness, and read-only posture are that spec's rules applied to this tool.
 2. **RDT-FR-02** Its `description()` returns the fixed text of the contract surface above, compiled into the binary, and its `parameters()` returns the JSON Schema for the three documented arguments with the documented parameter descriptions (per TLC-FR-05).
 3. **RDT-FR-03** The tool resolves the task through `../core/DRS-task-storage.md` (DRS-FR-38) at the moment of the call and reads the live prompt from that task's own `files/` folder through the same resolution, composing no path of its own from the id (per DRS-FR-36). It consults no index, so a successful read reflects the newest persisted live prompt even while `../core/BMI-bm25-indexing.md`'s tasks index is still catching up, and a prompt saved a moment ago reads back at once.
 4. **RDT-FR-04** The tool reads the **live prompt and nothing else**. It never reads an accepted history entry (`../core/DHS-task-history.md` DHS-FR-01), the candidate of a proposed edit (`../core/DCP-task-change-proposals.md` DCP-FR-01), a review log, or a conversation log, and it exposes no argument by which a model could name one: there is no version selector, no entry id, no revision, no timestamp, and no path. A task's settled versions are review provenance the author reads in their own rail, and an agent recommending on the strength of one would be recommending against the task as it now stands.
 5. **RDT-FR-05** The output is the structured `ReadTaskOutput` of the contract surface — a JSON object with stable named fields, carrying the prompt's text under `content` — which is the data-with-document case of TLC-FR-08 rather than the unwrapped-document form `RFT-read-file-tool.md` returns. The two arrive together because neither is usable alone: a prompt without its task's name and status is material the model cannot place, and the metadata without the prompt is a row it cannot act on, so returning the document unwrapped would cost a second call for facts this call already resolved.
 6. **RDT-FR-06** With both `offset` and `limit` absent, `content` is the **complete** text of the live prompt, whatever its length. The tool applies no size ceiling, no truncation, and no summarisation, and no elision but that of RDT-FR-IDKC. The conversation loop bounds what reaches the model (per `../ai/CVL-conversation-loop.md` CVL-FR-XMGI).
 7. **RDT-FR-VQYO** `offset` and `limit` select lines of the live prompt with exactly the meaning `RFT-read-file-tool.md` gives them for a file: a 0-based first line and a count (RFT-FR-07, RFT-FR-08), the same clamps, and empty `content` for an offset at or past the end (RFT-FR-09). Lines keep their own terminators.
 8. **RDT-FR-ANEC** A range read returns the same metadata as a whole read: `task_id`, `name`, `status`, and `prompt_path` do not change with `offset` or `limit`.
8. **RDT-FR-IDKC** `content` is reduced text (per `../core/DIM-document-images.md` DIM-FR-TSCK). Where it has an image, `images` holds its image list (DIM-FR-SBUW), with each image of the task resolved on the terms of `../core/DAS-task-assets.md` DAS-FR-22.
 9. **RDT-FR-07** The result carries exactly `task_id`, `name`, `status`, `prompt_path`, and `content`, and `images` where RDT-FR-IDKC gives it. The task's `created_at`, `updated_at`, its filed folder, its build state, its graduation run, and its pending-proposal flag are omitted: each is a fact about how the author is managing the task rather than about what it says, and a model can act on none of them.
 8. **RDT-FR-08** `name` and `status` are the task's current record as `../core/DRS-task-storage.md` holds it (DRS-FR-03). `status` is that record's own `TaskStatus` carried through unchanged and interpreted nowhere here: **every status task storage retains is readable on identical terms**, this tool carrying no precondition on status and refusing for none, and a status added to that type reaches this tool's output without a change to it.
 9. **RDT-FR-09** `prompt_path` is task-relative and informational, on the same terms `DST-task-search-tool.md` returns it (DST-FR-11): it names the prompt's position inside the task's own storage rather than a position in the project, so it is not a path `RFT-read-file-tool.md`'s tool resolves to this prompt, and the description tells the model so. It is returned because a model reasoning about a task is helped by knowing what the prompt is called, not because it is an argument to anything.
10. **RDT-FR-10** `task_id` is a task's own opaque id (`../core/DRS-task-storage.md` DRS-FR-02) and is what `DST-task-search-tool.md` returns, accepted unchanged. It is not a path of any kind, not a `prompt_path`, not a history entry's id, and not a version selector; a value that is any of those names no task and is therefore the unknown-task refusal rather than being interpreted as something else.
11. **RDT-FR-11** A `task_id` that is empty, or blank once trimmed, is the retryable `InvalidArgs` refusal of the contract surface.
12. **RDT-FR-12** A `task_id` naming no task in the project is the retryable `NotFound` refusal. A model that misremembered an id corrects it on a further call — or searches again — so telling it otherwise would cost it a task the worktree holds (per TLC-FR-11).
13. **RDT-FR-13** A task whose `files/` is not the single live prompt `../core/DRS-task-storage.md` DRS-FR-11 requires is the retryable inconsistent-task refusal, normalized to kind `Other`, carrying the typed `task_not_single_file` that resolution reported (DRS-FR-15). It is retryable because the model can name another task on its next call, and its message says the condition itself has to be resolved elsewhere so the model does not spend turns re-calling for this one. The tool chooses no file as the prompt on the author's behalf and repairs nothing.
14. **RDT-FR-14** With no project open the tool produces the shared no-open-project refusal (per TLC-FR-13), there being no worktree to resolve a task in.
15. **RDT-FR-15** The tool answers from disk as it stands and never blocks on background work (per TLC-FR-16). It waits on no index pass, no scan, and no watcher, so a task created since the last pass is readable before any pass has observed it, and one deleted since produces the unknown-task refusal although a search taken a moment earlier still named it.
16. **RDT-FR-16** The tool is read-only (per TLC-FR-17): it creates, modifies, and deletes no project file, no task file, no history entry, no proposal, no comment log, no index, and no other state, and it touches no repository state. Reading a task changes neither its `updated_at` nor its status, emits no `"tasks changed"` event, and leaves the prompt's own modification time as it was.
17. **RDT-FR-17** Each call emits under the `ai` and `backend` domains (per TLC-FR-14): an `INFO` record naming the tool, the `task_id` the model asked for, and how many bytes of prompt it returned, and a `WARN` record naming the tool, the `task_id` the model asked for, and the reason when it refuses. The `task_id` is the argument this specification names as loggable under TLC-FR-14's exception, and it is answerable for it: a record saying only that a task was read does not say which task, so a turn's reads cannot be followed when an agent's reasoning is being traced, and a refusal is unfollowable without the argument that caused it. It is recorded as the model composed it — untrimmed — and bounded: a `task_id` longer than 512 characters is recorded as its first 512 followed by an ellipsis, so that no value a model composes pushes a record past `../core/LGC-logging.md`'s per-record ceiling (LGC-FR-08). **No record carries the prompt's text, the task's name, its status, or its prompt path** — the prompt is the author's own unpublished material and the rest are fields this call returned.
18. **RDT-FR-18** A task that resolves and holds its one prompt, whose prompt nonetheless cannot be read — it does not decode as UTF-8, or the read itself failed — is the retryable unreadable-prompt refusal, normalized to kind `Other`. It is told apart from the two refusals either side of it because both would say something false about such a task: the task demonstrably exists, so the unknown-task sentence would send the model searching for an id that was never wrong, and its `files/` holds exactly the one file it should, so the inconsistent-task sentence would misdescribe its file set. No byte of the prompt reaches the message or any log record. A task in this state is unreachable through `DST-task-search-tool.md` in the first place — a prompt that does not decode contributes no chunks to any index (`../core/BMI-bm25-indexing.md` BMI-FR-09) — so the two tools never disagree about it, and this refusal is reached only by a model that already held the id.

## Non-functional requirements
- A call costs one task resolution and one whole-prompt read whatever range it returns, and nothing grows with how many tasks the project holds or how long a task's history has become: the history folder is neither walked nor read.
- The range arguments (RDT-FR-VQYO) match `RFT-read-file-tool.md`'s, so an agent that reads a large file in parts reads a large task prompt the same way. A prompt can be a long document, such as a design description of many pages, and an agent can then read only the passages it needs.
- The description is written so that a model reading every tool description in this group can tell them apart on their first sentences — this one reads a task it is given the id of, `DST-task-search-tool.md`'s finds which tasks bear on a topic, `RFT-read-file-tool.md`'s reads a project file it is given the path of, and `SPS-specification-search-tool.md`'s finds which specifications bear on a topic.
- Nothing in this tool requires network access.
