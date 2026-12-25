import { act, cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("../../environmentEvents", () => ({
  onEnvironmentChanged: () => Promise.resolve(() => {}),
}));
const api = vi.hoisted(() => ({
  listEnvironments: vi.fn(),
  appendLogRecords: vi.fn(),
}));
vi.mock("../../api", () => api);
/** The dialog has its own tests. Here it only ends. */
const dialog = vi.hoisted(() => ({ props: null as null | Record<string, never> }));
vi.mock("./MoveProject", () => ({
  MoveProject: (props: never) => {
    dialog.props = props;
    return null;
  },
}));

import { resetLogBufferForTest } from "../../logging";
import { resetEnvironmentsForTest } from "../../state/environments";
import { releaseToastsForRoot, resetToasts, visibleToasts } from "../../state/toasts";
import type { MovedProject } from "./MoveProject";
import { environment } from "../environments/testEnvironment";
import { MoveLayer } from "./MoveLayer";
import { PlaceControl } from "./PlaceControl";

interface Given {
  beforeMove: () => Promise<boolean>;
  onMoved: (moved: MovedProject) => Promise<void>;
}
const given = () => dialog.props as unknown as Given;

function show(projectId: string, over = {}) {
  const props = {
    projectId,
    projectName: "acme",
    flush: vi.fn().mockResolvedValue(true),
    moveHere: vi.fn().mockResolvedValue(undefined),
    onBusy: vi.fn(),
    onOpenRun: vi.fn(),
    onCommit: vi.fn(),
    openSettings: vi.fn(),
    onClose: vi.fn(),
    ...over,
  };
  render(<MoveLayer {...props} />);
  return props;
}

beforeEach(() => {
  resetEnvironmentsForTest();
  resetLogBufferForTest();
  resetToasts();
  api.listEnvironments.mockReset().mockResolvedValue([environment()]);
  api.appendLogRecords.mockReset().mockResolvedValue(undefined);
});
afterEach(() => {
  cleanup();
  resetEnvironmentsForTest();
  resetLogBufferForTest();
  resetToasts();
});

describe("the end of a move in this window", () => {
  it("NTF-FR-VSHL, MPU-FR-NLYY: the message waits for the destination, names both copies, and has a row for each thing to do", async () => {
    const props = show("/Users/me/acme");
    const project = "remote://b01d/home/me/acme";
    const left = [
      { name: "2", reason: "mcp_needs_trust" },
      { name: "docker", reason: "docker_not_found" },
    ];
    await given().onMoved({ project, place: "Build box", left });
    expect(props.moveHere).toHaveBeenCalledWith(project);
    expect(visibleToasts()).toEqual([]);
    releaseToastsForRoot(project);
    const [toast] = visibleToasts();
    expect(toast).toMatchObject({
      key: "project-moved",
      level: "Info",
      title: "acme is on Build box",
      body: "Runs continue there while this computer sleeps. The copy on this computer is still in /Users/me/acme.",
    });
    toast.rows?.forEach((row) => row.onActivate());
    expect(props.openSettings.mock.calls).toEqual([
      ["project", "mcp"],
      ["global", "docker"],
    ]);
  });

  it("NTF-FR-VSHL: back on this computer, it names the copy of the host", async () => {
    show("remote://b01d/home/me/acme");
    // The names of the environments are read.
    await act(async () => {});
    await given().onMoved({ project: "/Users/me/acme", place: null, left: [] });
    releaseToastsForRoot("/Users/me/acme");
    expect(visibleToasts()[0]).toMatchObject({
      title: "acme is on this computer",
      body: "The copy on Build box is still in /home/me/acme.",
    });
    expect(visibleToasts()[0].rows).toBeUndefined();
  });

  it("MPU-FR-RTHN: a write that cannot proceed closes the dialog, so its editor shows", async () => {
    const props = show("/Users/me/acme", { flush: vi.fn().mockResolvedValue(false) });
    await expect(given().beforeMove()).resolves.toBe(false);
    expect(props.onClose).toHaveBeenCalledTimes(1);
  });
});

describe("the place control", () => {
  it("STB-FR-NBXO, MPU-FR-SJSH: says where the project works, and opens the move", async () => {
    const onMove = vi.fn();
    const onSettings = vi.fn();
    render(<PlaceControl onMove={onMove} onSettings={onSettings} />);
    const control = screen.getByRole("button", { name: "This computer" });
    await userEvent.click(control);
    expect(screen.getByRole("menu")).toHaveTextContent("When it sleepsRuns wait");
    await userEvent.click(screen.getByRole("menuitem", { name: "Move project…" }));
    expect(onMove).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("menu")).toBeNull();
    // The dialog gives the focus back to this control.
    expect(control).toHaveFocus();
    await userEvent.click(control);
    await userEvent.click(screen.getByRole("menuitem", { name: "Environment settings" }));
    expect(onSettings).toHaveBeenCalledTimes(1);
  });
});
