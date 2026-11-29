/**
 * The failure lines are the sentences of the specifications, word for word
 * (`CMT-comments.md` CMT-FR-ESNG, CMT-FR-ZZSU, `ACT-action-control.md`
 * ACT-FR-KWTE).
 */
import { describe, expect, it } from "vitest";

import { COMMENTS_LOAD_FAILED, DISCUSSIONS_LOAD_FAILED } from "./loadFailureText";

describe("the failure lines of a failed read", () => {
  it("CMT-FR-ESNG, ACT-FR-KWTE: a failed read of the discussions says the sentence of the spec", () => {
    expect(DISCUSSIONS_LOAD_FAILED).toBe("Discussions could not be loaded.");
  });

  it("CMT-FR-ZZSU: a failed read of the comments says the sentence of the spec", () => {
    expect(COMMENTS_LOAD_FAILED).toBe("Comments could not be loaded.");
  });
});
