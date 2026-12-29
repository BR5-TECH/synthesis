import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { resetLogBufferForTest } from "../logging";
import type {
  AgenticVendorId,
  ProjectAgenticStageIntegrations,
  StageAgentRef,
  StageBackendChoice,
  StageIntegration,
} from "../types";
import { GraduationStageClis, offersChoice, stageChoiceError } from "./GraduationStageClis";

// SET-FR-EHKP through SET-FR-HJJV, SET-FR-EMBY, SET-FR-GJWG, SET-FR-BUDZ,
// SET-FR-FCGN: the agent rows of the Project settings Implementation section.
const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

const inherited = (vendor: AgenticVendorId | null = "claude_code"): StageIntegration => ({
  vendor,
  resolution: "inherited",
  overrideVendor: null,
});
const overridden = (vendor: StageAgentRef): StageIntegration => ({
  vendor,
  resolution: "overridden",
  overrideVendor: vendor,
});

interface Backend {
  sets: { stage: string; vendor: string | null }[];
  refuse: string | null;
  /** Resolves the held stage read, where the test holds it. */
  release: (() => void) | null;
}

function backend(
  initial: Partial<ProjectAgenticStageIntegrations> = {},
  options: { holdRead?: boolean; failRead?: boolean; project?: AgenticVendorId | null } = {},
): Backend {
  let state: ProjectAgenticStageIntegrations = {
    work: inherited(),
    review: inherited(),
    semanticRebase: inherited(),
    prMaintenance: inherited(),
    driftCheck: inherited(),
    choosable: ["claude_code", "codex"],
    ...initial,
  };
  const b: Backend = { sets: [], refuse: null, release: null };
  invokeMock.mockImplementation((cmd: string, args?: Record<string, unknown>) => {
    switch (cmd) {
      case "append_log_records":
        return Promise.resolve();
      case "get_project_agentic_integration":
        return Promise.resolve({
          vendor: options.project === undefined ? "claude_code" : options.project,
          resolution: "inherited",
          overrideVendor: null,
        });
      case "get_project_agentic_stage_integrations":
        if (options.failRead) return Promise.reject("store_failed");
        if (options.holdRead) {
          return new Promise((resolve) => {
            b.release = () => resolve(state);
          });
        }
        return Promise.resolve(state);
      case "set_project_agentic_stage_integration": {
        const { stage, vendor } = args as { stage: string; vendor: StageAgentRef | null };
        if (b.refuse) return Promise.reject(b.refuse);
        b.sets.push({ stage, vendor });
        const field = { semantic_rebase: "semanticRebase", pr_maintenance: "prMaintenance", drift_check: "driftCheck" }[stage] ?? stage;
        state = { ...state, [field]: vendor ? overridden(vendor) : inherited() };
        return Promise.resolve(state);
      }
      default:
        return Promise.reject(new Error(`unexpected command ${cmd}`));
    }
  });
  return b;
}

/** SET-FR-FCGN: the disabled entry of an empty Protocol backends group. */
const NO_BACKENDS = "Add backends in Settings → AI providers → Agentic AI";

type RowName = "work" | "review" | "reconciliation" | "pr-maintenance" | "drift-check";
const row = (stage: RowName) =>
  within(screen.getByTestId(`graduation-stage-${stage}`));
const select = (stage: RowName) =>
  row(stage).getByRole("combobox") as HTMLSelectElement;
const optionTexts = (stage: RowName) =>
  Array.from(select(stage).options).map((o) => o.textContent);

beforeEach(() => {
  invokeMock.mockReset();
  resetLogBufferForTest();
});
afterEach(() => cleanup());

describe("GraduationStageClis", () => {
  it("SET-FR-EHKP: with one choosable CLI the rows do not render", async () => {
    backend({ choosable: ["claude_code"] });
    const { container } = render(<GraduationStageClis />);
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("get_project_agentic_stage_integrations"),
    );
    // The mocked reads are already resolved: one act flushes them.
    await act(async () => {});
    expect(container).toBeEmptyDOMElement();
  });

  it("SET-FR-EHKP, AII-FR-BGCM: a CLI that is not implemented does not count and is not offered", async () => {
    backend({ choosable: ["claude_code", "opencode"] });
    const { container } = render(<GraduationStageClis />);
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("get_project_agentic_stage_integrations"),
    );
    await act(async () => {});
    expect(container).toBeEmptyDOMElement();
  });

  it("SET-FR-EHKP, AII-FR-BGCM: the same flush shows the rows once two implemented CLIs are choosable, without the other one", async () => {
    // The positive control of the two empty cases above: after the same one
    // flush, the rows are on screen, so an empty render there is the rule.
    backend({ choosable: ["claude_code", "codex", "opencode"] });
    render(<GraduationStageClis />);
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("get_project_agentic_stage_integrations"),
    );
    await act(async () => {});
    expect(screen.getByLabelText("Work agent")).toBeInTheDocument();
    expect(optionTexts("work")).toEqual(["Same as project (Claude Code)", "Claude Code", "Codex", NO_BACKENDS]);
  });

  it("SET-FR-EHKP, SET-FR-EMBY, SET-FR-YERT, SET-FR-GJWG: with two CLIs each row offers Same as project first, then each CLI", async () => {
    backend({ review: overridden("codex") });
    render(<GraduationStageClis />);
    expect(await screen.findByLabelText("Work agent")).toBeInTheDocument();
    expect(screen.getByLabelText("Review agent")).toBeInTheDocument();
    for (const stage of ["work", "review", "drift-check"] as const) {
      expect(optionTexts(stage)).toEqual(["Same as project (Claude Code)", "Claude Code", "Codex", NO_BACKENDS]);
    }
    // No protocol backend serves these two, so they have no group of them.
    expect(screen.getByLabelText("Reconciliation agent")).toBe(select("reconciliation"));
    expect(screen.getByLabelText("PR maintenance agent")).toBe(select("pr-maintenance"));
    expect(screen.getByLabelText("Drift check agent")).toBe(select("drift-check"));
    for (const name of ["reconciliation", "pr-maintenance"] as const) {
      expect(optionTexts(name)).toEqual(["Same as project (Claude Code)", "Claude Code", "Codex"]);
    }
    expect(select("work").value).toBe("");
    expect(select("review").value).toBe("codex");
    const note = screen.getByText(/The Work agent writes the change, and corrects conflicts of merges and pull requests\./);
    expect(note).toHaveTextContent(/The Review agent reviews it\./);
    expect(note).toHaveTextContent(/The Reconciliation agent joins a stream update that Git cannot join\./);
    expect(note).toHaveTextContent(/The PR maintenance agent writes pull request text\./);
    expect(note).toHaveTextContent(/The Drift check agent compares the HLD, the specifications, and the code, and changes nothing\./);
    expect(screen.getByText(/applies to your own runs only/)).toBeInTheDocument();
    expect(screen.getByText(/protocol backend accepts steering while it runs/)).toBeInTheDocument();
    expect(screen.getByText(/own model and\s+effort from Settings → AI providers → Agentic AI/)).toBeInTheDocument();
  });

  it("SET-FR-NCSF: a choice persists at once, and Same as project sends no vendor", async () => {
    const b = backend();
    const user = userEvent.setup();
    render(<GraduationStageClis />);
    await screen.findByLabelText("Work agent");

    await user.selectOptions(select("work"), "codex");
    await waitFor(() => expect(select("work").value).toBe("codex"));
    expect(b.sets).toEqual([{ stage: "work", vendor: "codex" }]);
    expect(select("review").value).toBe("");

    await user.selectOptions(select("work"), "");
    await waitFor(() => expect(b.sets).toHaveLength(2));
    expect(b.sets[1]).toEqual({ stage: "work", vendor: null });
    await waitFor(() => expect(select("work").value).toBe(""));
  });

  it.each([
    ["reconciliation", "semantic_rebase"],
    ["pr-maintenance", "pr_maintenance"],
    ["drift-check", "drift_check"],
  ] as const)("SET-FR-NCSF: a choice of the %s row saves the stage %s", async (name, stage) => {
    const b = backend();
    const user = userEvent.setup();
    render(<GraduationStageClis />);
    await screen.findByLabelText("Work agent");
    await user.selectOptions(select(name), "codex");
    await waitFor(() => expect(select(name).value).toBe("codex"));
    expect(b.sets).toEqual([{ stage, vendor: "codex" }]);
    expect(select("work").value).toBe("");
  });

  it("SET-FR-EHKP: an answer with fewer stages shows the rows of its stages alone", async () => {
    backend({ semanticRebase: undefined, prMaintenance: undefined, driftCheck: undefined });
    render(<GraduationStageClis />);
    expect(await screen.findByLabelText("Review agent")).toBeInTheDocument();
    expect(screen.queryByLabelText("Reconciliation agent")).toBeNull();
    expect(screen.queryByLabelText("PR maintenance agent")).toBeNull();
    expect(screen.queryByLabelText("Drift check agent")).toBeNull();
  });

  it("SET-FR-NCSF: the select keeps the focus while its choice saves", async () => {
    backend();
    const user = userEvent.setup();
    render(<GraduationStageClis />);
    await screen.findByLabelText("Work agent");
    select("work").focus();
    await user.selectOptions(select("work"), "codex");
    expect(select("work")).toHaveFocus();
    await waitFor(() => expect(select("work").value).toBe("codex"));
    expect(select("work")).toHaveFocus();
    expect(select("work")).not.toBeDisabled();
  });

  it("SET-FR-NCSF: a refused write keeps the previous choice and shows the refusal on its row", async () => {
    const b = backend();
    const user = userEvent.setup();
    render(<GraduationStageClis />);
    await screen.findByLabelText("Review agent");
    b.refuse = "not_verified";

    await user.selectOptions(select("review"), "codex");
    expect(await row("review").findByRole("alert")).toHaveTextContent(/\S/);
    expect(select("review").value).toBe("");
    expect(row("work").queryByRole("alert")).toBeNull();
    expect(b.sets).toEqual([]);
  });

  it("SET-FR-IBKP: an unavailable choice stays selected and names the CLI that runs instead", async () => {
    backend({
      work: { vendor: "claude_code", resolution: "override_unavailable", overrideVendor: "opencode" },
      choosable: ["claude_code", "codex"],
    });
    render(<GraduationStageClis />);
    await screen.findByLabelText("Work agent");
    expect(select("work").value).toBe("opencode");
    expect(optionTexts("work")).toEqual([
      "Same as project (Claude Code)",
      "Claude Code",
      "Codex",
      "OpenCode",
      NO_BACKENDS,
    ]);
    expect(row("work").getByTestId("graduation-stage-work-unavailable")).toHaveTextContent(
      "OpenCode is not available. Claude Code runs this stage instead.",
    );
    expect(row("review").queryByRole("status")).toBeNull();
  });

  it("SET-FR-HJJV: the rows render nothing while the read is outstanding", async () => {
    const b = backend({}, { holdRead: true });
    const { container } = render(<GraduationStageClis />);
    await waitFor(() => expect(b.release).not.toBeNull());
    expect(container).toBeEmptyDOMElement();
    b.release?.();
    expect(await screen.findByLabelText("Work agent")).toBeInTheDocument();
  });

  it("SET-FR-HJJV: a failed read says the agent choice could not be read", async () => {
    backend({}, { failRead: true });
    render(<GraduationStageClis />);
    expect(await screen.findByTestId("graduation-stage-load-error")).toHaveTextContent(
      "The agent choice for implementation runs could not be read.",
    );
    expect(screen.queryByLabelText("Work agent")).toBeNull();
  });

  it("SET-FR-EHKP: with no project CLI the first entry is Same as project alone", async () => {
    backend({ work: inherited(null), review: inherited(null) }, { project: null });
    render(<GraduationStageClis />);
    await screen.findByLabelText("Work agent");
    expect(optionTexts("work")[0]).toBe("Same as project");
  });
});

/** A protocol backend as a stage choice (AIC-FR-TYCZ). */
function choice(over: Partial<StageBackendChoice> = {}): StageBackendChoice {
  return {
    ref: "protocol:pab-1",
    name: "Gemini coder",
    protocol: "acp",
    transport: "acp_websocket",
    work: { serves: true, cause: null },
    review: { serves: false, cause: "stage_not_bound" },
    ...over,
  };
}

describe("GraduationStageClis with protocol backends", () => {
  it("SET-FR-EHKP, SET-FR-EMBY: the rows group the local CLIs and the protocol backends, and a stage that no backend serves has local CLIs alone", async () => {
    backend({ backends: [choice()] });
    render(<GraduationStageClis />);
    await screen.findByLabelText("Work agent");
    const groups = (name: RowName) =>
      Array.from(select(name).querySelectorAll("optgroup")).map((g) => g.label);
    expect(groups("work")).toEqual(["Local CLIs", "Protocol backends"]);
    expect(groups("reconciliation")).toEqual(["Local CLIs"]);
    expect(groups("pr-maintenance")).toEqual(["Local CLIs"]);
    // A drift check uses the review binding of a backend.
    expect(groups("drift-check")).toEqual(["Local CLIs", "Protocol backends"]);
    expect(optionTexts("drift-check").at(-1)).toBe(optionTexts("review").at(-1));
    const local = select("work").querySelector('optgroup[label="Local CLIs"]');
    expect(Array.from(local?.querySelectorAll("option") ?? []).map((o) => o.textContent)).toEqual([
      "Claude Code",
      "Codex",
    ]);
  });

  it("SET-FR-EHKP: a backend that serves a stage is a choice besides the project vendor", async () => {
    backend({ choosable: ["claude_code"], backends: [choice()] });
    render(<GraduationStageClis />);
    expect(await screen.findByLabelText("Work agent")).toBeInTheDocument();
  });

  it("SET-FR-EHKP: a backend that serves no stage is no choice, so the rows stay away", async () => {
    backend({
      choosable: ["claude_code"],
      backends: [choice({ work: { serves: false, cause: "not_verified" }, review: { serves: false, cause: "not_verified" } })],
    });
    const { container } = render(<GraduationStageClis />);
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("get_project_agentic_stage_integrations"),
    );
    await act(async () => {});
    expect(container).toBeEmptyDOMElement();
  });

  it("SET-FR-BUDZ: an entry names the backend with its protocol and transport, and a backend that does not serve the stage is disabled with its cause", async () => {
    backend({
      backends: [
        choice(),
        choice({
          ref: "protocol:pab-2",
          name: "Acme reviewer",
          protocol: "a2a",
          transport: "a2a_jsonrpc",
          work: { serves: false, cause: "skill_missing" },
          review: { serves: true, cause: null },
        }),
      ],
    });
    render(<GraduationStageClis />);
    await screen.findByLabelText("Work agent");
    const work = Array.from(select("work").options).filter((o) => o.value.startsWith("protocol:"));
    expect(work.map((o) => [o.textContent, o.disabled])).toEqual([
      ["Gemini coder · ACP · WebSocket", false],
      ["Acme reviewer · A2A (the skill is missing from the card)", true],
    ]);
    const review = Array.from(select("review").options).filter((o) => o.value.startsWith("protocol:"));
    expect(review.map((o) => [o.textContent, o.disabled])).toEqual([
      ["Gemini coder · ACP · WebSocket (not bound to this stage)", true],
      ["Acme reviewer · A2A", false],
    ]);
  });

  it("SET-FR-FCGN: with no backend the group holds one disabled entry that says where backends are added", async () => {
    backend({ backends: [] });
    render(<GraduationStageClis />);
    await screen.findByLabelText("Work agent");
    const group = select("work").querySelector('optgroup[label="Protocol backends"]');
    const entries = Array.from(group?.querySelectorAll("option") ?? []);
    expect(entries.map((o) => [o.textContent, o.disabled])).toEqual([[NO_BACKENDS, true]]);
  });

  it("SET-FR-NCSF: a protocol backend sends its protocol reference", async () => {
    const b = backend({ backends: [choice()] });
    const user = userEvent.setup();
    render(<GraduationStageClis />);
    await screen.findByLabelText("Work agent");
    await user.selectOptions(select("work"), "protocol:pab-1");
    await waitFor(() => expect(select("work").value).toBe("protocol:pab-1"));
    expect(b.sets).toEqual([{ stage: "work", vendor: "protocol:pab-1" }]);
  });

  it("SET-FR-NCSF: a refusal of a backend choice keeps the previous choice and says what to do", async () => {
    const b = backend({ backends: [choice()] });
    const user = userEvent.setup();
    render(<GraduationStageClis />);
    await screen.findByLabelText("Work agent");
    b.refuse = "stage_not_served";
    await user.selectOptions(select("work"), "protocol:pab-1");
    expect(await row("work").findByRole("alert")).toHaveTextContent(
      "That protocol backend does not serve this stage.",
    );
    expect(select("work").value).toBe("");
  });

  it("SET-FR-IBKP: a stored backend that does not serve the stage stays selected, and the row says runs cannot start", async () => {
    backend({
      backends: [choice({ review: { serves: false, cause: "not_verified" } })],
      review: {
        vendor: null,
        resolution: "override_unavailable",
        overrideVendor: "protocol:pab-1",
      },
    });
    render(<GraduationStageClis />);
    await screen.findByLabelText("Review agent");
    expect(select("review").value).toBe("protocol:pab-1");
    expect(row("review").getByTestId("graduation-stage-review-unavailable")).toHaveTextContent(
      "Runs of this stage cannot start until Gemini coder serves it again or another agent is chosen.",
    );
  });

  it("SET-FR-IBKP: a stored backend that no longer exists stays selected as one more entry", async () => {
    backend({
      backends: [],
      work: { vendor: null, resolution: "override_unavailable", overrideVendor: "protocol:gone" },
    });
    render(<GraduationStageClis />);
    await screen.findByLabelText("Work agent");
    expect(select("work").value).toBe("protocol:gone");
    expect(optionTexts("work")).toContain("The removed backend");
    expect(optionTexts("work")).not.toContain(NO_BACKENDS);
  });

  it("SET-FR-NCSF: each refusal code of a backend choice reads in words", () => {
    expect(stageChoiceError("unknown_backend")).toMatch(/no longer exists/);
    expect(stageChoiceError("not_verified")).toMatch(/not verified/);
    expect(stageChoiceError("unknown_stage")).toMatch(/not known/);
  });

  it("SET-FR-EHKP: a stored override keeps the rows, so the author can clear it", () => {
    const stages: ProjectAgenticStageIntegrations = {
      work: overridden("protocol:pab-1"),
      review: inherited(),
      choosable: ["claude_code"],
      backends: [],
    };
    expect(offersChoice(stages, "claude_code")).toBe(true);
    const none = { ...stages, work: inherited() };
    expect(offersChoice(none, "claude_code")).toBe(false);
    expect(offersChoice({ ...none, semanticRebase: overridden("codex") }, "claude_code")).toBe(true);
  });
});
