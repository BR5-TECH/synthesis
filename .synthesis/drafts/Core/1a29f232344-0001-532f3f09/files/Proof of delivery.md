## Intent

The proof of delivery that an implementation run makes must outlive the run branch, and the author must open it from the change itself. Today the page lives only on the run branch, so a merged or deleted branch loses it. In the target state the proof is stored beside its draft in the `synthesis` branch and is shared with the draft. The author opens it from the draft tab, and from the OpenSpec change tab, with one button in the tab's top chrome. The proof is also short, so a person reads it in 5 to 7 minutes.

## User journey

- As an author, I open a draft whose run finished. The top chrome shows a proof button beside the status and the GitHub link. I press it, and an overlay shows the proof. I read it without reading the diff. I close it with Escape, and focus returns to the button.
- As an author, I open the OpenSpec change tab of a change that an apply run delivered. The same button opens the proof of that run.
- As an author, I watch a run end. The button changes from "making the proof" to a usable button, with no reopen of the tab.
- As a teammate, or as the author on a second machine, I fetch `synthesis`. I open the proof from the draft, and the run branch does not need to exist.
- As an author, I run a draft again. After the final successful run, the button opens the proof of that run only.

## Requirements

### Storage and sharing
- The proof is stored in the `synthesis` branch, in the draft's own storage. The draft has at most one stored proof: the proof of its final successful run. A later successful run replaces it. A run that fails, is discarded, or ends with a missing proof leaves the stored proof as it is.
- The stored proof replaces the copy on the run branch. The run branch and the pull request no longer carry the page. The proof is no longer committed on the run branch.
- The proof step applies to a draft run, and to an OpenSpec apply run whose change was written by a propose run with a source draft. The apply proof is stored with that draft. A run with no draft to store the proof (a direct run, an apply run of a change with no propose draft) makes no proof step, and its `proof.state` is `off`.
- The draft storage accepts the stored proof. The proof never makes the draft inconsistent, and a delete of the draft removes it.
- The host writes the proof. This write is not an author edit. It is allowed while a run holds the draft, and it never changes the prompt of the draft.
- The stored proof is shared to the remote with the draft, without a further action of the author. A failure of the write to `synthesis`, of the commit, or of the push never fails a run and never delays it. A proof that the host wrote on disk is `saved`. A later sync failure never turns `saved` into `missing`. The application logs the failure with no page text.
- Saving a proof in the `synthesis` root is not a write to a main branch and needs no confirmation.
- The restart of a missing proof step writes the same stored proof. Publish to Pages reads the page from the same store.

### Reading
- The application reads a proof by draft. A read needs no run branch and no run record. It works on a second machine from the `synthesis` copy alone.
- The run region and the merge decision of the Factory read the proof from the same store. They offer the proof only where the run has a draft that holds one.
- The proof is in one of these states: none, being made, missing, saved, and not yet on this machine. Each state is stated in words.

### Button and overlay
- The draft tab and the OpenSpec change tab each show one proof button in the top chrome, beside the status and the GitHub link. It has a text label and an accessible name.
- The button is absent where the draft has no run that the proof step applies to. It shows "making the proof" with no action while the step runs. It is disabled, with the reason, where the proof is missing or not yet on this machine. It is enabled where a proof is saved.
- The button follows `"graduation run changed"` and the state of the stored proof. It changes with no reopen of the tab, and it announces the change to assistive technology.
- The button stays enabled while a run locks the draft. Reading a proof is not a write.
- The button opens the existing floating proof overlay of the run region (per `GRU-graduation-runs.md` GRU-FR-ROBY, `SNV-shell-navigation.md` SNV-FR-56). The overlay has no second viewer. The overlay is read only: it offers no restart, no publish, and no run picker. The overlay is not a region of the draft tab, so the rule that no region of the tab is a floating overlay gets this one exception.
- The overlay closes on Escape and on a click outside it, returns focus to the button, and closes when the window opens or closes a project.

### Content of the proof
- The proof stays one self-contained HTML page. It states what the work did, with the before and the after of the changed text.
- The page has at most 2000 words, and a person reads it in 5 to 7 minutes.
- A diagram is inline static SVG. The page loads no script.
- A screenshot is allowed only where the work changed the UI, at most 2, each inlined as a data URL.
- These limits are in the instructions of the `proof-of-delivery` skill only. The host enforces no limit on words or screenshots.

### Non-functional
- The page is untrusted agent output. Every viewer shows it in the restricted frame with scripts, storage, and network off.
- The page stays out of the context of every agent: the draft discussion, the input of the next run, and the review.
- The branch growth that comes from stored pages is accepted for now. A cap and a removal policy are out of scope.

### Out of scope
- Older proofs, a run picker, restart or publish from the overlay, a size cap, and a retention policy.

## Expected deliverables

- The behaviour above, built and working in the draft tab, the OpenSpec change tab, the run region, and the merge decision.
- The specifications that this change alters are updated to the target state: `POD-proof-of-delivery.md` (storage, the runs it applies to, the read by draft), the draft storage and sync specifications, `NAW-new-artifact.md`, `OCW-openspec-change-workspace.md`, `GRU-graduation-runs.md`, and `MGD-merge-decision.md`. The `proof-of-delivery` skill states the content limits.
- Definition of done:
  - After a final successful run, the proof is in the `synthesis` branch beside its draft, and the run branch holds no proof page.
  - A proof button opens the proof from the draft tab and from the OpenSpec change tab, with the run branch deleted.
  - A second machine that fetched `synthesis` opens the proof.
  - The button shows each of its states, and it changes with no reopen.
  - A `synthesis` write failure leaves the run completed and the proof `saved`.
  - A run with no draft shows no proof button and makes no proof step.
  - The overlay shows the page with scripts and network off, closes on Escape, and returns focus to the button.
  - A new successful run replaces the stored proof.