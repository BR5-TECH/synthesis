import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { invoke } from "@tauri-apps/api/core";

import { resetLogBufferForTest } from "../logging";
import type { ProjectAgenticStageIntegrations, WorkStreamSummary } from "../types";
import { GraduationStart } from "./GraduationStart";
import { StageAgentLines, stageAgentText } from "./GraduationStart/stageAgents";
import {
  BACKEND_START_REFUSALS,
  backendStartRefusalMessage,
  parseBackendStartRefusal,
} from "./protocolBackendText";
import { chooseRunningStream } from "../test/graduationStartHarness";

// GSD-FR-YDJG / GSD-FR-RMIL: the stage agent lines of the graduation start
// dialog, and the refusal of a start for a protocol backend under its stage.
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const invoked = vi.mocked(invoke);

const STREAM: WorkStreamSummary = {
  stream: {
    id: "editor-work",
    name: "editor-work",
    projectKey: "/Users/demo/dev/acme",
    branch: "synthesis-work/stream/editor-work",
    baseBranch: "main",
    baseRevision: "a91bc04",
    worktreePath: "/tmp/editor-work",
    createdAt: "2026-09-06T09:00:00Z",
    isMissing: false,
  },
  queuedRunCount: 0,
  aheadOfBase: 0,
  behindBase: 0,
  baseTipRevision: "a91bc04",
  missingCommits: [],
  branchMissing: false,
};

const STAGES: ProjectAgenticStageIntegrations = {
  work: { vendor: "claude_code", resolution: "inherited", overrideVendor: null },
  review: {
    vendor: "protocol:pab-18c2f-0",
    resolution: "overridden",
    overrideVendor: "protocol:pab-18c2f-0",
  },
  choosable: ["claude_code", "codex"],
  backends: [
    {
      ref: "protocol:pab-18c2f-0",
      name: "Gemini coder",
      protocol: "acp",
      transport: "acp_websocket",
      work: { serves: false, cause: "stage_not_bound" },
      review: { serves: true, cause: null },
    },
  ],
};

let stages: ProjectAgenticStageIntegrations | null;
let refusal: string | null;

beforeEach(() => {
  stages = STAGES;
  refusal = null;
  resetLogBufferForTest();
  invoked.mockReset();
  invoked.mockImplementation((command: string) => {
    switch (command) {
      case "append_log_records":
        return Promise.resolve(undefined);
      case "list_work_streams":
        return Promise.resolve([STREAM]);
      case "get_project_agentic_stage_integrations":
        return stages ? Promise.resolve(stages) : Promise.reject("store_failed");
      case "start_graduation":
        return refusal ? Promise.reject(refusal) : Promise.resolve({ id: "g-1" });
      default:
        return Promise.reject(new Error(`unexpected command ${command}`));
    }
  });
});
afterEach(cleanup);

function draw() {
  render(
    <GraduationStart draftId="d-1" draftName="artifact-window" onClose={vi.fn()} onStarted={vi.fn()} />,
  );
}

describe("the stage agent lines (GSD-FR-YDJG)", () => {
  it("GSD-FR-YDJG: the dialog reads the stage agents on open and names each one", async () => {
    draw();
    expect(await screen.findByTestId("graduation-start-agent-work")).toHaveTextContent(
      "Work · Claude Code",
    );
    expect(screen.getByTestId("graduation-start-agent-review")).toHaveTextContent(
      "Review · Gemini coder · ACP · WebSocket",
    );
    expect(invoked).toHaveBeenCalledWith("get_project_agentic_stage_integrations");
  });

  it("GSD-FR-YDJG: a failed read says that the agents could not be read", async () => {
    stages = null;
    draw();
    expect(await screen.findByTestId("graduation-start-agents-failed")).toHaveTextContent(
      "could not be read",
    );
    expect(screen.queryByTestId("graduation-start-agent-work")).toBeNull();
  });

  it("GSD-FR-YDJG: an A2A backend has no transport, a removed one and no agent read in words", () => {
    const backends = [
      {
        ref: "protocol:a" as const,
        name: "Acme reviewer",
        protocol: "a2a" as const,
        transport: "a2a_jsonrpc" as const,
        work: { serves: true, cause: null },
        review: { serves: true, cause: null },
      },
    ];
    expect(stageAgentText("protocol:a", backends)).toBe("Acme reviewer · A2A");
    expect(stageAgentText("protocol:gone", backends)).toBe("a removed protocol backend");
    expect(stageAgentText(null, backends)).toBe("no agent");
    expect(stageAgentText("codex", backends)).toBe("Codex");
  });
});

describe("a start refused for a protocol backend (GSD-FR-RMIL)", () => {
  it("GSD-FR-RMIL: the refusal renders under the line of the stage it names, with its correction", async () => {
    refusal = "exchange_no_token:review:pab-18c2f-0";
    draw();
    await screen.findByTestId("graduation-start-agent-review");
    await chooseRunningStream();
    await waitFor(() => expect(screen.getByTestId("graduation-start-confirm")).toBeEnabled());
    await userEvent.click(screen.getByTestId("graduation-start-confirm"));

    const line = await screen.findByTestId("graduation-start-agent-refusal-review");
    expect(line).toHaveAttribute("role", "alert");
    expect(line).toHaveTextContent("Add a GitHub token for the origin remote");
    // Under the Review line, and not as the general refusal at the foot.
    const review = screen.getByTestId("graduation-start-agent-review");
    expect(review.compareDocumentPosition(line) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(screen.queryByTestId("graduation-start-agent-refusal-work")).toBeNull();
    expect(screen.queryByTestId("graduation-start-error")).toBeNull();
    // The wire text is not the message.
    expect(line.textContent).not.toContain("exchange_no_token");
  });

  it("GSD-FR-RMIL: with no stage line the refusal names its stage itself", () => {
    render(
      <StageAgentLines
        refusal={{ code: "image_empty", stage: "work", backendId: "pab-1" }}
      />,
    );
    expect(screen.getByTestId("graduation-start-agent-refusal-work")).toHaveTextContent(
      "Work: This backend has no container image.",
    );
  });

  it("GSD-FR-RMIL: each refusal code has its own correction", () => {
    const words = BACKEND_START_REFUSALS.map((code) =>
      backendStartRefusalMessage({ code, stage: "work", backendId: "pab-1" }),
    );
    expect(words[0]).toMatch(/Verify it/);
    expect(words[1]).toMatch(/Bind it to the stage/);
    expect(words[2]).toMatch(/GitHub origin remote/);
    expect(words[3]).toMatch(/GitHub token/);
    expect(words[4]).toMatch(/container image/);
    expect(new Set(words).size).toBe(BACKEND_START_REFUSALS.length);
  });

  it("GSD-FR-RMIL: only a well-formed protocol refusal is read as one", () => {
    expect(parseBackendStartRefusal("stage_not_served:work:pab-1")).toEqual({
      code: "stage_not_served",
      stage: "work",
      backendId: "pab-1",
    });
    expect(parseBackendStartRefusal(new Error("backend_not_verified:review:pab:2"))).toEqual({
      code: "backend_not_verified",
      stage: "review",
      backendId: "pab:2",
    });
    expect(parseBackendStartRefusal("docker_backend_unverified")).toBeNull();
    expect(parseBackendStartRefusal("image_empty:build:pab-1")).toBeNull();
    expect(parseBackendStartRefusal("image_empty:work:")).toBeNull();
    expect(parseBackendStartRefusal("unknown_code:work:pab-1")).toBeNull();
    expect(parseBackendStartRefusal(42)).toBeNull();
  });
});
