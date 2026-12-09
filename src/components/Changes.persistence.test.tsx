import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, screen } from "@testing-library/react";

import { PANEL_RECORD_DEBOUNCE_MS } from "./Changes/usePanelRecord";
import { resetLogBufferForTest } from "../logging";
import { resetAppPreferencesCache } from "../state/appPreferences";
import { resetPanelReveals } from "../state/panelReveal";
import { selectorButton, selectorValue } from "../test/selectors";
import {
  LIB,
  SKILL,
  changeSet,
  checkbox,
  makeBackend,
  renderPanel,
  resetHandlers,
  row,
  type Backend,
} from "../test/changesFixtures";
import type { ChangesPanelState } from "../types";

const invokeMock = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => {}),
}));

const backend = (config: Backend = {}) =>
  makeBackend(invokeMock)({ strict: true, uncommitted: changeSet([SKILL, LIB]), ...config });

const saves = () =>
  invokeMock.mock.calls
    .filter((c) => c[0] === "save_changes_panel_state")
    .map((c) => (c[1] as { state: ChangesPanelState }).state);

const filterInput = () => screen.getByLabelText<HTMLInputElement>("Filter files");

/** Let the debounce run out, under fake timers. */
async function advance(ms: number) {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(ms);
  });
}

beforeEach(() => {
  resetPanelReveals();
  resetLogBufferForTest();
  resetAppPreferencesCache();
  resetHandlers();
  invokeMock.mockReset();
});

afterEach(async () => {
  cleanup();
  vi.useRealTimers();
  resetLogBufferForTest();
});

describe("the Commits panel view is restored per worktree (CHG-FR-07, PSS-FR-MXLU)", () => {
  it("CHG-FR-07, PSS-FR-MXLU: restores the saved lens and text search", async () => {
    backend({
      panelState: {
        mode: "uncommitted",
        artifactTypeFilter: "all_files",
        textFilter: "Lib",
      },
    });
    renderPanel();

    // Library.tsx has no artifact type: only the restored All files lens shows it.
    await screen.findByText("Library.tsx");
    expect(selectorValue("Filter by type")).toBe("files");
    expect(filterInput().value).toBe("Lib");
    expect(screen.queryByText("onboarding.md")).not.toBeInTheDocument();
  });

  it("CHG-FR-15: opens on All artifacts where nothing is saved", async () => {
    backend({ panelState: { mode: "uncommitted" } });
    renderPanel();

    await screen.findByText("onboarding.md");
    expect(selectorValue("Filter by type")).toBe("artifacts");
    expect(filterInput().value).toBe("");
    expect(screen.queryByText("Library.tsx")).not.toBeInTheDocument();
  });

  it("CHG-FR-15, PSS-FR-MXLU: a saved lens this build does not know opens on All artifacts", async () => {
    backend({
      panelState: {
        mode: "uncommitted",
        artifactTypeFilter: "no_such_type" as ChangesPanelState["artifactTypeFilter"],
      },
    });
    renderPanel();

    await screen.findByText("onboarding.md");
    expect(selectorValue("Filter by type")).toBe("artifacts");
  });

  it("CHG-FR-07, CHG-FR-17, PSS-FR-MXLU: a collapsed folder is saved and is collapsed again on the next mount", async () => {
    backend({ panelState: { mode: "uncommitted" } });
    renderPanel();
    await screen.findByText("onboarding.md");

    vi.useFakeTimers();
    fireEvent.click(row(".claude"));
    expect(screen.queryByText("onboarding.md")).not.toBeInTheDocument();
    await advance(PANEL_RECORD_DEBOUNCE_MS);
    expect(saves()).toHaveLength(1);
    const saved = saves()[0];
    expect(saved.collapsedPaths).toEqual(["r:d:.claude"]);

    // The worktree is opened again: the panel mounts on the saved record.
    cleanup();
    vi.useRealTimers();
    invokeMock.mockReset();
    backend({ panelState: saved });
    renderPanel();
    await screen.findByText(".claude");
    expect(screen.queryByText("onboarding.md")).not.toBeInTheDocument();
  });
});

describe("the Commits panel view is saved on change (CHG-FR-07, PSS-FR-MXLU)", () => {
  it("CHG-FR-07, CHG-FR-32, PSS-FR-MXLU: writes the whole record once after a burst of typing, and no check", async () => {
    backend({ panelState: { mode: "uncommitted", targetBranch: "develop" } });
    renderPanel();
    await screen.findByText("onboarding.md");

    vi.useFakeTimers();
    // A tick is never part of the record (CHG-FR-32).
    fireEvent.click(checkbox("onboarding.md"));
    fireEvent.change(filterInput(), { target: { value: "o" } });
    fireEvent.change(filterInput(), { target: { value: "onb" } });
    await advance(PANEL_RECORD_DEBOUNCE_MS - 1);
    expect(saves()).toHaveLength(0);

    await advance(1);
    expect(saves()).toEqual([
      {
        mode: "uncommitted",
        targetBranch: "develop",
        artifactTypeFilter: "all_artifacts",
        textFilter: "onb",
        collapsedPaths: [],
      },
    ]);
  });

  it("CHG-FR-07, PSS-FR-MXLU: a lens change is saved in the wire vocabulary", async () => {
    backend({ panelState: { mode: "uncommitted", targetBranch: "main" } });
    renderPanel();
    await screen.findByText("onboarding.md");

    vi.useFakeTimers();
    fireEvent.click(selectorButton("Filter by type", "files"));
    await advance(PANEL_RECORD_DEBOUNCE_MS);
    expect(saves()).toHaveLength(1);
    expect(saves()[0].artifactTypeFilter).toBe("all_files");
  });

  it("CHG-FR-07: a mode change writes at once and carries a pending view change with it", async () => {
    backend({ panelState: { mode: "uncommitted", targetBranch: "main" } });
    renderPanel();
    await screen.findByText("onboarding.md");

    vi.useFakeTimers();
    fireEvent.change(filterInput(), { target: { value: "onb" } });
    fireEvent.click(screen.getByRole("radio", { name: "Branch" }));
    await advance(0);
    expect(saves()).toEqual([
      expect.objectContaining({ mode: "branch", targetBranch: "main", textFilter: "onb" }),
    ]);

    // The pending debounce was replaced by that write, not added to it.
    await advance(PANEL_RECORD_DEBOUNCE_MS * 2);
    expect(saves()).toHaveLength(1);
  });

  it("PSS-FR-MXLU: the restore writes nothing back", async () => {
    backend({
      panelState: {
        mode: "uncommitted",
        targetBranch: "main",
        artifactTypeFilter: "all_files",
        textFilter: "Lib",
        collapsedPaths: ["u:d:docs"],
      },
    });
    // Fake before the render, so a debounce the restore starts is one the
    // test advances. Time still passes, so `findByText` works.
    vi.useFakeTimers({ shouldAdvanceTime: true });
    renderPanel();
    await screen.findByText("Library.tsx");

    await advance(PANEL_RECORD_DEBOUNCE_MS * 3);
    expect(saves()).toHaveLength(0);
  });

  it("PSS-FR-MXLU: a change made before the restore lands is kept and saved", async () => {
    backend();
    const answer = invokeMock.getMockImplementation()!;
    let release!: (state: ChangesPanelState) => void;
    invokeMock.mockImplementation((cmd: string, args?: unknown) =>
      cmd === "load_changes_panel_state"
        ? new Promise<ChangesPanelState>((resolve) => (release = resolve))
        : answer(cmd, args),
    );
    renderPanel();

    // The search is live before the record lands.
    fireEvent.change(filterInput(), { target: { value: "Lib" } });
    vi.useFakeTimers();
    await act(async () => {
      release({
        mode: "uncommitted",
        targetBranch: "main",
        artifactTypeFilter: "all_files",
        textFilter: "spec",
      });
    });
    await advance(0);

    // The author's text stays; the field the author did not touch is restored.
    expect(filterInput().value).toBe("Lib");
    expect(selectorValue("Filter by type")).toBe("files");

    // The record still holds the old text, so the change is written.
    await advance(PANEL_RECORD_DEBOUNCE_MS);
    expect(saves()).toEqual([
      expect.objectContaining({ textFilter: "Lib", artifactTypeFilter: "all_files" }),
    ]);
  });

  it("CHG-FR-07: a mode change made before the restore lands is written at once", async () => {
    backend();
    const answer = invokeMock.getMockImplementation()!;
    let release!: (state: ChangesPanelState) => void;
    invokeMock.mockImplementation((cmd: string, args?: unknown) =>
      cmd === "load_changes_panel_state"
        ? new Promise<ChangesPanelState>((resolve) => (release = resolve))
        : answer(cmd, args),
    );
    renderPanel();

    fireEvent.click(screen.getByRole("radio", { name: "Branch" }));
    vi.useFakeTimers();
    await act(async () => {
      release({ mode: "uncommitted", targetBranch: "main" });
    });
    await advance(0);
    expect(saves()).toEqual([expect.objectContaining({ mode: "branch", targetBranch: "main" })]);
  });

  it("PSS-FR-MXLU: a failed write is written again on the next change", async () => {
    backend({ panelState: { mode: "uncommitted", targetBranch: "main" } });
    const answer = invokeMock.getMockImplementation()!;
    let failures = 1;
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "save_changes_panel_state" && failures > 0) {
        failures -= 1;
        return Promise.reject(new Error("disk full"));
      }
      return answer(cmd, args);
    });
    renderPanel();
    await screen.findByText("onboarding.md");

    vi.useFakeTimers();
    fireEvent.change(filterInput(), { target: { value: "onb" } });
    await advance(PANEL_RECORD_DEBOUNCE_MS);
    expect(saves()).toHaveLength(1);

    // A burst that ends on the text of the failed write still writes it: the
    // failed text is not taken as stored.
    fireEvent.change(filterInput(), { target: { value: "x" } });
    fireEvent.change(filterInput(), { target: { value: "onb" } });
    await advance(PANEL_RECORD_DEBOUNCE_MS);
    expect(saves()).toHaveLength(2);
    expect(saves()[1].textFilter).toBe("onb");
  });

  it("PSS-FR-MXLU: a burst that ends on the stored view writes nothing", async () => {
    backend({ panelState: { mode: "uncommitted", targetBranch: "main" } });
    renderPanel();
    await screen.findByText("onboarding.md");

    vi.useFakeTimers();
    fireEvent.change(filterInput(), { target: { value: "x" } });
    fireEvent.change(filterInput(), { target: { value: "" } });
    fireEvent.click(row(".claude"));
    fireEvent.click(row(".claude"));
    await advance(PANEL_RECORD_DEBOUNCE_MS * 3);
    expect(saves()).toHaveLength(0);
  });

  it("CHG-FR-25, PSS-FR-MXLU: a write still in its debounce is dropped when the panel unmounts", async () => {
    backend({ panelState: { mode: "uncommitted", targetBranch: "main" } });
    renderPanel();
    await screen.findByText("onboarding.md");

    vi.useFakeTimers();
    fireEvent.change(filterInput(), { target: { value: "onb" } });
    // A worktree switch unmounts the panel after the backend points at the
    // new worktree, so this record must not be written there.
    cleanup();
    await advance(PANEL_RECORD_DEBOUNCE_MS * 3);
    expect(saves()).toHaveLength(0);
  });

  it("CHG-FR-07: a record that cannot be read leaves the defaults, and the next change writes the whole record", async () => {
    backend({ fail: { load_changes_panel_state: "unreadable" } });
    renderPanel();
    await screen.findByText("onboarding.md");
    expect(selectorValue("Filter by type")).toBe("artifacts");
    expect(saves()).toHaveLength(0);

    vi.useFakeTimers();
    fireEvent.change(filterInput(), { target: { value: "onb" } });
    await advance(PANEL_RECORD_DEBOUNCE_MS);
    expect(saves()).toEqual([
      {
        mode: "uncommitted",
        targetBranch: "main",
        artifactTypeFilter: "all_artifacts",
        textFilter: "onb",
        collapsedPaths: [],
      },
    ]);
  });

  it("CHG-FR-54, CHG-FR-07: a reveal relaxes the filters, and the relaxed view is saved", async () => {
    backend({
      panelState: {
        mode: "uncommitted",
        targetBranch: "main",
        artifactTypeFilter: "all_artifacts",
        textFilter: "onb",
      },
    });
    const { revealFile } = renderPanel();
    await screen.findByText("onboarding.md");

    vi.useFakeTimers();
    act(() => revealFile(LIB.path));
    await advance(0);
    expect(screen.getByText("Library.tsx")).toBeInTheDocument();
    expect(filterInput().value).toBe("");

    await advance(PANEL_RECORD_DEBOUNCE_MS);
    expect(saves()).toEqual([
      expect.objectContaining({ artifactTypeFilter: "all_files", textFilter: "" }),
    ]);
  });
});
