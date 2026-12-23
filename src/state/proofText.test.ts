import { describe, expect, it } from "vitest";
import { missingReason, proofRefusal } from "./proofText";

describe("the words of the proof of delivery", () => {
  it.each([
    ["turn_failed", "The proof turn failed."],
    ["timed_out", "The proof turn reached its time limit."],
    ["launch_failed", "The proof turn could not start."],
    ["proof_asked_question", "The proof turn asked a question. The question is in the run log."],
    ["file_missing", "The proof turn wrote no page."],
    ["not_html", "The page that the proof turn wrote is not HTML."],
    ["store_failed", "The application could not save the page."],
    [null, "The cause was not recorded."],
  ])("POD-FR-VSOX: the missing code %s has its words", (code, words) => {
    expect(missingReason(code)).toBe(words);
  });

  it.each([
    ["proof_not_missing", "The proof is not missing now."],
    [{ code: "proof_target_gone" }, "The branch of the run no longer exists."],
    ["queue_busy", "Another run holds the queue of this run. Try again when it ends."],
    ["proof_no_draft", "The run has no source draft."],
    ["proof_superseded", "A later run made the stored proof."],
    ["proof_not_saved", "The proof is not saved."],
    ["proof_replaced", "A later run replaced the proof."],
    ["proof_not_here", "The proof is not yet on this machine."],
    ["run_not_found", "The run was not found."],
    ["something_else", "The proof operation was refused."],
  ])("POD-FR-AKZX: the refusal %s has its words", (reason, words) => {
    expect(proofRefusal(reason)).toBe(words);
  });
});
