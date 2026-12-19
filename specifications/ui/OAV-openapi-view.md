# OpenAPI view

**Spec code:** `OAV`

## Intent
An OpenAPI document is hard to read as raw JSON or YAML: an author must follow paths, schemas, and references by eye. The **API view** shows such a file in the Editor as interactive API documentation, rendered by Swagger UI, beside its source text. The author reads the operations, their parameters, and their schemas, and can send a request to the API from the view ("Try it out") without a second tool. The source text stays the only editable surface. Out of scope: editing the document through the API view, the resolution of a `$ref` to another file or URL, and the validation of the document against the OpenAPI schema.

## Functional requirements
1. **OAV-FR-KDWT** An **OpenAPI file** is a source file (per `ESH-editor-source-files.md` ESH-FR-SSDV) whose final filename extension is `.json`, `.yaml`, or `.yml`, matched without regard to letter case, and whose buffer reads as a mapping with an `openapi` value that is a string that starts with `3.`, or with a `swagger` value of `"2.0"`.
2. **OAV-FR-RXHN** A Markdown file (per `ESH-editor-source-files.md` ESH-FR-FKZB) is never an OpenAPI file, whatever its text holds.
3. **OAV-FR-BMQE** An Editor tab on an OpenAPI file has two views. The **Source view** is the source surface of `ESH-editor-source-files.md` ESH-FR-SSDV. The **API view** is the Swagger UI rendering of the buffer, which fills the document column.
4. **OAV-FR-VGZC** The action cluster of an OpenAPI tab has the **API / Source toggle** in the place of the editing-mode toggle (per `EDT-editor.md` EDT-FR-16). It is an icon button that the keyboard can reach and operate. Its accessible name and tooltip state the view it switches to: "Show OpenAPI source" or "Show API view".
5. **OAV-FR-PLTS** An OpenAPI tab opens on the API view when its buffer is an OpenAPI document at load. A tab whose buffer becomes an OpenAPI document after it opened gets the toggle and stays on the Source view.
6. **OAV-FR-JCYE** A tab that has the toggle keeps it while its buffer does not read as JSON or YAML. It loses the toggle, and shows the Source view, when its buffer reads as a document that is not OpenAPI.
   - *Why:* a syntax error in the middle of an edit must not take the view away from the author.
7. **OAV-FR-NWUA** The API view reads the buffer again after each change of the buffer: an edit, an undo, a redo, a reload after an external change, or a reset after a rollback. It shows the document within 500 ms of the last change.
8. **OAV-FR-HFQO** When the buffer does not read as JSON or YAML, the API view shows the statement "The OpenAPI document has an error", the reason of the parser, and a **Show source** button. The button switches the tab to the Source view and puts the caret at the line of the error when the parser gives one.
9. **OAV-FR-CDKI** The view of an OpenAPI tab is view state. A switch of the view leaves the buffer unchanged, does not mark the file dirty, adds no undo step, and is not saved. The write schedule, the save, and the external-change rules of `EDT-editor.md` apply in both views.
10. **OAV-FR-ZTMB** Opening Find or Find & Replace while the API view shows switches the tab to the Source view first (per `EFR-editor-find-replace.md`). Activating a comment thread while the API view shows switches the tab to the Source view and shows the fragment of that thread.
11. **OAV-FR-YRSL** While an OpenAPI tab holds a pending proposal (per `PCR-prompt-change-review.md` PCR-FR-QHZN), the tab shows the review on its source surface (per `ESH-editor-source-files.md` ESH-FR-SRVW) and the toggle is disabled. When the proposal closes, the toggle is enabled again.
12. **OAV-FR-EGNA** On an OpenAPI tab that accepts no input, the API / Source toggle stays enabled. The API view is read-only in each state of the tab: nothing in it changes a byte of the buffer.
13. **OAV-FR-WQUB** The API view shows the info block, the servers, the operations grouped by tag, the parameters, the request bodies, the responses, and the schemas of the document, as Swagger UI renders them. Each operation starts collapsed.
14. **OAV-FR-XFLC** The API view follows the theme of the application. In the light theme and in the dark theme, its text, its method badges, and its code blocks are legible against its background.
15. **OAV-FR-TAPV** The API view resolves each `$ref` inside the document. It reads no file and no URL to resolve a `$ref` to another document, and it shows such a reference as not resolved.
16. **OAV-FR-MIDK** Each operation in the API view has the **Try it out** control of Swagger UI. The author fills the parameters and the request body and selects **Execute**. The API view then shows the request URL, the response status, the response headers, and the response body.
17. **OAV-FR-QSNO** The API view sends each request of Try it out, and each token request of the Authorize dialog, through `"send an HTTP request"`, and never from the webview. It sends nothing else over the network.
    - *Why:* a request from the webview to another origin fails the CORS check of most APIs.
18. **OAV-FR-GFIU** When `"send an HTTP request"` returns an error, the API view shows the error message in the response area of the operation. A response with a status of 400 or more is a response, and the view shows it as a response.
19. **OAV-FR-OSAJ** Values the author types in Try it out and in the Authorize dialog are view state of the tab. They are not written to disk, they are not part of a log record, and they are gone when the tab closes.
20. **OAV-FR-IMRY** Each switch of the view of an OpenAPI tab logs one `DEBUG` record under the `frontend` domain through `src/logging.ts`, with the name of the new view. A failure to render the API view logs one `WARN` record with the reason. No record holds text from the document.
21. **OAV-FR-UQCP** The Swagger UI code loads the first time an API view shows, and not when the application starts.

## User stories
- As an API designer, I want to read my OpenAPI document as API documentation in the Editor, so that I can check paths and schemas without a second tool.
- As a developer, I want to send a request to an operation from the document, so that I can check the API against its description.

## UI contract boundary
- **Owned by the UI**: the detection of an OpenAPI file from its name and its buffer, the API / Source toggle and the view state of an OpenAPI tab, the Swagger UI rendering with its theme, the error statement and the Show source button, the Try it out values and the Authorize values, and the conversion of a Try it out request or an Authorize token request to the payload of `"send an HTTP request"` and of its result to the response that Swagger UI shows.
- **Delegated to backend (abstract)**: `"load artifact contents by id"` and `"save artifact contents"`, owned by `../core/PST-project-storage.md`, serve an OpenAPI file as they serve every other file. `"send an HTTP request"`, owned by `../core/OHR-openapi-http-request.md`, sends each request of Try it out and each Authorize token request. `"append log records (records)"`, owned by `../core/LGC-logging.md`, carries the records of OAV-FR-IMRY.

## Non-functional requirements
- The renderer is `swagger-ui-react`, under the Apache-2.0 licence.
- A document of 5 000 lines renders in the API view without a freeze of the Editor that the author can see.
- The Swagger UI styles apply inside the API view alone and change no other surface of the application.
