# Create document tool

**Spec code:** `CDT`
**HLD:** FA-1, DR-4

## Intent
The tool an agent uses to make a document that the project does not have yet: a high-level design, a guide, a decision record. An author who asks for a document gets the document, with no file to prepare first. The rules are few on purpose. The name, the folder, and the content are matters of the project, so the tool takes any path of the project and refuses only what would change or lose something, and a diagram that does not draw. A project can have one HLD file, or one for each component, and the tool makes each of them in the same way. Out of scope: a change of a file that exists, which is `PPC-propose-prompt-changes-tool.md`'s; a new change request, which is `PND-propose-new-draft-tool.md`'s; and the removal of a file.

## Functional requirements
1. **CDT-FR-QMZE** The tool exists as a `rig` portable tool named `create_document` and conforms to `TLC-tool-conventions.md` in full. Its description and its parameter schema are the fixed texts of the contract surface.
2. **CDT-FR-GVTB** A call makes the file at `path` in the active worktree, with `content` as its text or empty, and makes each folder that is missing. The text gets the line endings of the project (per `../core/PSS-project-settings-storage.md` PSS-FR-17).
3. **CDT-FR-LSHO** With `hld` true, the path goes to the end of the HLD files of the project (per `../core/HLI-hld-index.md` HLI-FR-MNWL), and the files that are HLD files already stay. Without it, a file that resolves to no type gets the type `doc` (per `../core/ASC-artifact-scanning.md` ASC-FR-05).
   - *Why:* the text tools can then edit the new document in the same turn.
4. **CDT-FR-WNAY** The tool refuses a path where a file or a folder stands, a path outside the project, a path in `.synthesis`, and a path in Git metadata (per `../core/FSA-filesystem-access.md` FSA-FR-MJWX). A refusal and a failure leave no new file and change no file.
5. **CDT-FR-WWNK** A `content` with a broken diagram is the **broken diagram** refusal, and no file is made. In a Markdown file (`*.md`, `*.markdown`), each `mermaid` and `calm` fence is checked (per `../ai/CVL-conversation-loop.md` CVL-FR-KGDP). An architecture file (`*.calm.json`) is one CALM source in whole, and it is checked by `PDM-propose-diagram-changes-tool.md` PDM-FR-KLQK. An empty `content` and each other file are not checked.
5. **CDT-FR-RCUJ** A call does not end the turn, and it appends no comment. The agent tells the author the path in its answer.
6. **CDT-FR-KVBD** The new file is not committed, and the tool runs no main branch write check (per `../core/GTC-git.md` GTC-FR-EMLM). The commit is an act of the author.
7. **CDT-FR-YTPE** Each turn that has the plan-work set has the tool (per `../ai/CVL-conversation-loop.md` CVL-FR-HDQY). An advisor and a sub-agent do not get it.
8. **CDT-FR-EXNI** Each call logs one record under the `ai` and `backend` domains (per TLC-FR-14): the path, the count of characters, whether it is an HLD file, and the refusal where there is one. No record holds text of the document.

## User stories
- As an author, I want my agent to write the first design of a new project, so that I read a document and prepare no file.
- As an author of a large project, I want one design for each component, so that each team reads its own part.

## Contract surface
### The description
> Create a new file of the project for a document, such as a high-level design, a guide, or a decision record. Use it when the author wants a document that does not exist yet. Give the text in `content` when you have it. Leave `content` out to create an empty file, and offer the text as edits after that. Load the `mermaid` or the `calm` skill before you write a diagram: a document with a diagram that does not draw is refused, with the error. Pass `hld` as true for a high-level design file: a project can have one for the whole system, or one for each component. The path can be in any folder, and missing folders are made. It never changes a file that exists: for that one, offer edits. Your turn goes on after this call: tell the author the path, and what is still open in the text.

### Arguments
```
CreateDocumentArgs {
  path:     string,    // project-relative path of the new file
  content:  string?,   // the complete text; absent for an empty file
  hld:      bool?      // true for a high-level design file
}
```

### Output
`{ created: true, path }`

### Refusals
- **no open project** — the shared refusal of `TLC-tool-conventions.md`.
- **bad path** — kind `InvalidArgs`, retryable: *"Give a path inside the project, for example `docs/HLD.md`."*
- **exists already** — kind `InvalidArgs`, retryable: *"Something with this path exists already, and this tool changes nothing that exists. Offer edits of that document, or give another path."*
- **broken diagram** — kind `InvalidArgs`, retryable: *"A diagram in the document does not draw. <each broken diagram as the correction message names it>. Correct it, or leave it out, and call again."* (per `../ai/CVL-conversation-loop.md` CVL-FR-EFYJ)
- **not created** — kind `Other`, retryable: *"The document could not be created."*

### Side effects
Declared in full (per TLC-FR-17): one new file with its missing folders, and one entry in the HLD files of the Factory settings or in the type assignments of the project.

## Non-functional requirements
- Nothing in this tool needs network access.
