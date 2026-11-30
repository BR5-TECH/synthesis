import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { resetLogBufferForTest } from "../logging";
import type {
  AgenticVendorId,
  ProjectAgenticStageIntegrations,
  StageIntegration,
} from "../types";
import { GraduationStageClis } from "./GraduationStageClis";

// SET-FR-EHKP through SET-FR-HJJV: the Work CLI and Review CLI rows of the
// Project settings Implementation section.
const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

const inherited = (vendor: AgenticVendorId | null = "claude_code"): StageIntegration => ({
  vendor,
  resolution: "inherited",
  overrideVendor: null,
});
const overridden = (vendor: AgenticVendorId): StageIntegration => ({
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
        const { stage, vendor } = args as { stage: "work" | "review"; vendor: AgenticVendorId | null };
        if (b.refuse) return Promise.reject(b.refuse);
        b.sets.push({ stage, vendor });
        state = { ...state, [stage]: vendor ? overridden(vendor) : inherited() };
        return Promise.resolve(state);
      }
      default:
        return Promise.reject(new Error(`unexpected command ${cmd}`));
    }
  });
  return b;
}

const row = (stage: "work" | "review") =>
  within(screen.getByTestId(`graduation-stage-${stage}`));
const select = (stage: "work" | "review") =>
  row(stage).getByRole("combobox") as HTMLSelectElement;
const optionTexts = (stage: "work" | "review") =>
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
    expect(screen.getByLabelText("Work CLI")).toBeInTheDocument();
    expect(optionTexts("work")).toEqual(["Same as project (Claude Code)", "Claude Code", "Codex"]);
  });

  it("SET-FR-EHKP, SET-FR-YERT: with two CLIs both rows offer Same as project first, then each CLI", async () => {
    backend({ review: overridden("codex") });
    render(<GraduationStageClis />);
    expect(await screen.findByLabelText("Work CLI")).toBeInTheDocument();
    expect(screen.getByLabelText("Review CLI")).toBeInTheDocument();
    for (const stage of ["work", "review"] as const) {
      expect(optionTexts(stage)).toEqual(["Same as project (Claude Code)", "Claude Code", "Codex"]);
    }
    expect(select("work").value).toBe("");
    expect(select("review").value).toBe("codex");
    expect(
      screen.getByText(/Work CLI writes the change and the Review CLI reviews it/),
    ).toBeInTheDocument();
    expect(screen.getByText(/applies to your own runs only/)).toBeInTheDocument();
    expect(screen.getByText(/own model and\s+effort from Global settings/)).toBeInTheDocument();
  });

  it("SET-FR-NCSF: a choice persists at once, and Same as project sends no vendor", async () => {
    const b = backend();
    const user = userEvent.setup();
    render(<GraduationStageClis />);
    await screen.findByLabelText("Work CLI");

    await user.selectOptions(select("work"), "codex");
    await waitFor(() => expect(select("work").value).toBe("codex"));
    expect(b.sets).toEqual([{ stage: "work", vendor: "codex" }]);
    expect(select("review").value).toBe("");

    await user.selectOptions(select("work"), "");
    await waitFor(() => expect(b.sets).toHaveLength(2));
    expect(b.sets[1]).toEqual({ stage: "work", vendor: null });
    await waitFor(() => expect(select("work").value).toBe(""));
  });

  it("SET-FR-NCSF: the select keeps the focus while its choice saves", async () => {
    backend();
    const user = userEvent.setup();
    render(<GraduationStageClis />);
    await screen.findByLabelText("Work CLI");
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
    await screen.findByLabelText("Review CLI");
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
    await screen.findByLabelText("Work CLI");
    expect(select("work").value).toBe("opencode");
    expect(optionTexts("work")).toEqual([
      "Same as project (Claude Code)",
      "Claude Code",
      "Codex",
      "OpenCode",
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
    expect(await screen.findByLabelText("Work CLI")).toBeInTheDocument();
  });

  it("SET-FR-HJJV: a failed read says the CLI choice could not be read", async () => {
    backend({}, { failRead: true });
    render(<GraduationStageClis />);
    expect(await screen.findByTestId("graduation-stage-load-error")).toHaveTextContent(
      "could not be read",
    );
    expect(screen.queryByLabelText("Work CLI")).toBeNull();
  });

  it("SET-FR-EHKP: with no project CLI the first entry is Same as project alone", async () => {
    backend({ work: inherited(null), review: inherited(null) }, { project: null });
    render(<GraduationStageClis />);
    await screen.findByLabelText("Work CLI");
    expect(optionTexts("work")[0]).toBe("Same as project");
  });
});
