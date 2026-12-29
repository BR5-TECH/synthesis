import { describe, expect, it } from "vitest";

import { STREAM_ERRORS } from "../../types";
import { refusalText } from "./refusals";

const DOCKER = "Settings → Machines → Docker";

describe("an update refused because its agent cannot start", () => {
  it.each([
    [STREAM_ERRORS.vendorImageUnconfigured, `Set one in ${DOCKER}.`],
    [STREAM_ERRORS.vendorImageInvalid, `Correct it in ${DOCKER}.`],
    [STREAM_ERRORS.vendorExecutionUnsupported, "Choose another one in Settings → Runs → Implementation."],
    [STREAM_ERRORS.dockerBackendUnverified, `Verify it in ${DOCKER}.`],
    [STREAM_ERRORS.devcontainerConfigMissing, `Choose one in ${DOCKER}.`],
    [STREAM_ERRORS.devcontainerConfigInvalid, "Correct the file, then update again."],
    [STREAM_ERRORS.devcontainerCliMissing, `Verify it in ${DOCKER}.`],
    [STREAM_ERRORS.dockerCliRequired, `Set it in ${DOCKER}.`],
    [STREAM_ERRORS.devcontainerAgentCliMissing, `Add it in ${DOCKER}, and build again.`],
  ])("WSS-FR-HRYI: %s says what to configure", (code, action) => {
    const text = refusalText(code);
    expect(text).toContain(action);
    expect(text).toContain("Nothing was written.");
  });
});
