/**
 * The words of the proof of delivery (`POD-proof-of-delivery.md`), for the run
 * region and the proof button.
 */

/** POD-FR-VSOX: why the page is missing, in words. */
export function missingReason(error: string | null | undefined): string {
  switch (error) {
    case "turn_failed":
      return "The proof turn failed.";
    case "timed_out":
      return "The proof turn reached its time limit.";
    case "launch_failed":
      return "The proof turn could not start.";
    case "proof_asked_question":
      return "The proof turn asked a question. The question is in the run log.";
    case "file_missing":
      return "The proof turn wrote no page.";
    case "not_html":
      return "The page that the proof turn wrote is not HTML.";
    case "store_failed":
      return "The application could not save the page.";
    default:
      return "The cause was not recorded.";
  }
}

/** The code of a refusal: a bare string, or the `code` of an error object. */
export function proofCode(reason: unknown): string {
  if (typeof reason === "string") return reason;
  if (reason && typeof reason === "object" && typeof (reason as { code?: unknown }).code === "string") {
    return (reason as { code: string }).code;
  }
  return String(reason);
}

/** POD-FR-AKZX / POD-FR-PVYT: a refusal of a proof operation, in words. */
export function proofRefusal(reason: unknown): string {
  switch (proofCode(reason)) {
    case "proof_not_missing":
      return "The proof is not missing now.";
    case "proof_target_gone":
      return "The branch of the run no longer exists.";
    case "queue_busy":
      return "Another run holds the queue of this run. Try again when it ends.";
    case "proof_no_draft":
      return "The run has no source draft.";
    case "proof_superseded":
      return "A later run made the stored proof.";
    case "proof_not_saved":
      return "The proof is not saved.";
    case "proof_replaced":
      return "A later run replaced the proof.";
    case "proof_not_here":
      return "The proof is not yet on this machine.";
    case "run_not_found":
      return "The run was not found.";
    default:
      return "The proof operation was refused.";
  }
}
