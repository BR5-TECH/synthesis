import { describe, expect, it } from "vitest";

import { fixFor } from "./providerFix";

describe("the act that ends the cause of a failure", () => {
  it.each([
    ["login_required", "sign_in"],
    ["spend_not_confirmed", "price"],
    ["host_key_unconfirmed", "check"],
    ["host_key_mismatch", "check"],
    ["ssh_needs_approval", "check"],
    ["tool_missing", "check"],
    ["ssh_key_locked", "check"],
    ["token_rejected", "edit"],
    ["a_code_of_a_later_version", "edit"],
    // The project does not permit another machine.
    ["codex_login_folder", undefined],
    [null, undefined],
  ])("RXU-FR-XJOD: %s", (code, kind) => {
    expect(fixFor(code)?.kind).toBe(kind);
  });
});
