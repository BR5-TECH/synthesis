/**
 * A failed file operation of the Project panel's context menu
 * (`../../specifications/ui/LCM-library-context-menu.md` LCM-FR-02,
 * LCM-FR-03, `NTF-notifications.md` NTF-FR-TSRL): an Error toast with a
 * sentence for an action, a sentence inline for a Paste, and a log record
 * with the code and no path.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => {}),
}));

import { flushLogs, resetLogBufferForTest } from "../logging";
import { resetPanelReveals } from "../state/panelReveal";
import { resetToasts, visibleToasts } from "../state/toasts";
import { baseTree, expandedAll, makeTreeStubs, renderLibrary } from "../test/libraryFixtures";
import {
  libraryFailureCause,
  libraryFailureCode,
  pasteFailureLine,
} from "./Library/operationFailure";

const { mockInvoke } = makeTreeStubs(invokeMock);

beforeEach(() => {
  resetLogBufferForTest();
  resetPanelReveals();
  resetToasts();
  invokeMock.mockReset();
});
afterEach(() => {
  cleanup();
  resetLogBufferForTest();
  resetToasts();
});

function failureRecords(): Array<{ level: string; fields: Record<string, unknown> }> {
  flushLogs();
  return invokeMock.mock.calls
    .filter((c) => c[0] === "append_log_records")
    .flatMap((c) => (c[1] as { records: Array<Record<string, unknown>> }).records)
    .filter((r) => r.message === "project panel: file operation failed") as never;
}

describe("the words and the code of a failure", () => {
  it("LCM-FR-02: a typed failure has its own sentence and its code", () => {
    const e = "destination already exists: /Users/me/project/specifications/a.md";
    expect(libraryFailureCause(e)).toBe("An item with that name is already there.");
    expect(libraryFailureCode(e)).toBe("destination already exists");
    expect(libraryFailureCause(new Error("file not found: /x"))).toBe("The item is no longer on disk.");
    expect(libraryFailureCode("path escapes project root")).toBe("path escapes project root");
  });

  it("LCM-FR-02: an untyped failure has a general sentence and the code unknown, never its text", () => {
    const e = new Error("io error: Permission denied (os error 13) at /Users/me/secret");
    expect(libraryFailureCause(e)).toBe("The file system refused the change.");
    expect(libraryFailureCode(e)).toBe("unknown");
  });

  it("LCM-FR-03: the paste line says what failed and why", () => {
    expect(pasteFailureLine("destination already exists: /a/b")).toBe(
      "The item could not be pasted. An item with that name is already there.",
    );
  });
});

describe("a failed operation in the panel (NTF-FR-TSRL)", () => {
  it("NTF-FR-TSRL, LCM-FR-02: a rename that fails shows an Error toast, no line in the panel, and logs the code", async () => {
    mockInvoke(
      {
        tree: () => baseTree(),
        rename_path: () => {
          throw "destination already exists: /Users/me/project/.claude/skills/welcome.md";
        },
      },
      expandedAll(baseTree()),
    );
    renderLibrary();

    fireEvent.contextMenu(await screen.findByText("onboarding.md"));
    const menu = document.querySelector(".menu") as HTMLElement;
    fireEvent.click(within(menu).getByText("Rename"));
    const input = screen.getByLabelText("New name");
    fireEvent.change(input, { target: { value: "welcome.md" } });
    fireEvent.keyDown(input, { key: "Enter" });

    await waitFor(() =>
      expect(visibleToasts().find((t) => t.key === "library-rename-failed")).toMatchObject({
        level: "Error",
        title: "Item not renamed",
        body: "An item with that name is already there.",
      }),
    );
    expect(screen.queryByText(/already exists/)).not.toBeInTheDocument();
    const records = failureRecords();
    expect(records).toHaveLength(1);
    expect(records[0].level).toBe("WARN");
    expect(records[0].fields).toEqual({ operation: "rename", code: "destination already exists" });
    expect(JSON.stringify(records[0])).not.toContain("/Users/me");
  });

  it("NTF-FR-TSRL, LCM-FR-02: a delete that fails shows an Error toast", async () => {
    mockInvoke(
      {
        tree: () => baseTree(),
        delete_path: () => {
          throw "file not found: /Users/me/project/AGENTS.md";
        },
      },
      expandedAll(baseTree()),
    );
    renderLibrary();

    fireEvent.contextMenu(await screen.findByText("AGENTS.md"));
    const menu = document.querySelector(".menu") as HTMLElement;
    fireEvent.click(within(menu).getByText("Delete"));

    await waitFor(() =>
      expect(visibleToasts().find((t) => t.key === "library-delete-failed")).toMatchObject({
        level: "Error",
        title: "Item not deleted",
        body: "The item is no longer on disk.",
      }),
    );
    expect(screen.getByText("AGENTS.md")).toBeInTheDocument();
  });

  it("NTF-FR-TSRL, LCM-FR-04: an assign of a type that fails shows an Error toast and logs the code", async () => {
    mockInvoke(
      {
        tree: () => baseTree(),
        assign_artifact_type: () => {
          throw "path escapes project root";
        },
      },
      expandedAll(baseTree()),
    );
    renderLibrary();

    fireEvent.contextMenu(await screen.findByText("onboarding.md"));
    const menu = document.querySelector(".menu") as HTMLElement;
    fireEvent.click(within(menu).getByText("Artifact Type"));
    fireEvent.click(within(menu).getByText("Spec"));

    await waitFor(() =>
      expect(visibleToasts().find((t) => t.key === "library-assign_type-failed")).toMatchObject({
        level: "Error",
        title: "Type not assigned",
        body: "The item is not inside the project.",
      }),
    );
    const records = failureRecords();
    expect(records.map((r) => r.level)).toEqual(["WARN"]);
    expect(records[0].fields).toEqual({ operation: "assign_type", code: "path escapes project root" });
  });

  it("NTF-FR-TSRL, LCM-FR-04: a clear of a type that fails shows an Error toast and logs the code", async () => {
    mockInvoke(
      {
        tree: () => baseTree(),
        clear_artifact_type: () => {
          throw new Error("io error: Permission denied at /Users/me/project/.claude");
        },
      },
      expandedAll(baseTree()),
    );
    renderLibrary();

    fireEvent.contextMenu(await screen.findByText("onboarding.md"));
    const menu = document.querySelector(".menu") as HTMLElement;
    fireEvent.click(within(menu).getByText("Artifact Type"));
    fireEvent.click(within(menu).getByText("Clear Type"));

    await waitFor(() =>
      expect(visibleToasts().find((t) => t.key === "library-clear_type-failed")).toMatchObject({
        level: "Error",
        title: "Type not cleared",
        body: "The file system refused the change.",
      }),
    );
    const records = failureRecords();
    expect(records.map((r) => r.level)).toEqual(["WARN"]);
    expect(records[0].fields).toEqual({ operation: "clear_type", code: "unknown" });
    expect(JSON.stringify(records[0])).not.toContain("/Users/me");
  });
});
