import { describe, expect, it } from "vitest";

import { STREAM_ERRORS } from "../../types";
import { refusalText } from "./refusals";

describe("a merge refused for a missing Docker socket", () => {
  it("GSD-FR-BXKR: the row says it in words, names the path, and says nothing was written", () => {
    const text = refusalText(`${STREAM_ERRORS.dockerSocketUnavailable}: /run/x/docker.sock`);
    expect(text).toContain("/run/x/docker.sock");
    expect(text).toContain("Start Docker or restore the socket");
    expect(text).toContain("Settings → Machines → Docker");
    expect(text).toContain("Nothing was written.");
    expect(text).not.toContain(STREAM_ERRORS.dockerSocketUnavailable);
  });

  it("a refusal that carries no path still reads as a sentence", () => {
    const text = refusalText(STREAM_ERRORS.dockerSocketUnavailable);
    expect(text).toContain("configured path");
  });
});
