import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, renderHook, waitFor } from "@testing-library/react";

import type { ProjectHandle, ProjectWindow, ProjectWindowsSnapshot } from "../types";

const api = vi.hoisted(() => ({
  listProjectWindows: vi.fn(),
  listEnvironmentWindows: vi.fn(),
  currentProjectWindow: vi.fn(),
  attachProjectToWindow: vi.fn(),
  openProjectAtPath: vi.fn(),
  openProjectWindow: vi.fn(),
  activateProjectWindow: vi.fn(),
  requestProjectWindowClose: vi.fn(),
  closeProject: vi.fn(),
  closeProjectWindow: vi.fn(),
  stopEnvironmentProject: vi.fn(),
  appendLogRecords: vi.fn(),
}));
vi.mock("../api", () => api);

const prefs = vi.hoisted(() => ({
  loadAppPreferences: vi.fn(),
  patchAppPreferences: vi.fn(),
  resetAppPreferencesCache: vi.fn(),
}));
vi.mock("../state/appPreferences", () => prefs);

const workspaceSave = vi.hoisted(() => ({
  releaseWorkspaceSave: vi.fn(),
  resetWorkspaceSaveForTest: vi.fn(),
}));
vi.mock("../state/workspaceSave", () => workspaceSave);

const listeners = vi.hoisted(() => ({
  changed: null as null | ((s: ProjectWindowsSnapshot) => void),
  closeRequested: null as null | ((projectId: string) => void),
  menu: new Map<string, () => void>(),
}));
vi.mock("../events", () => ({
  MENU_NEW_TAB: "menu:new-tab",
  onProjectWindowsChanged: (fn: (s: ProjectWindowsSnapshot) => void) => {
    listeners.changed = fn;
    return Promise.resolve(() => {});
  },
  onProjectWindowCloseRequested: (fn: (projectId: string) => void) => {
    listeners.closeRequested = fn;
    return Promise.resolve(() => {});
  },
  onMenuEvent: (event: string, run: () => void) => {
    listeners.menu.set(event, run);
    return Promise.resolve(() => {});
  },
}));

import { getWindowProjectId, setWindowProjectId } from "../api/invoke";
import { resetLogBufferForTest } from "../logging";
import { PROJECT_TAB_CLOSE_FAILED_KEY, PROJECT_TAB_SWITCH_FAILED_KEY } from "../state/shellToasts";
import { resetToasts, visibleToasts } from "../state/toasts";
import {
  countRunsInFlight,
  restoresGeometry,
  useProjectTabs,
  type ProjectTabsDeps,
} from "./useProjectTabs";

function handle(name: string): ProjectHandle {
  return {
    name,
    path: `/work/${name}`,
    activeWorktreePath: `/work/${name}`,
    rememberedWorktreeUnavailable: false,
  };
}

function win(name: string, over: Partial<ProjectWindow> = {}): ProjectWindow {
  return {
    projectId: `/work/${name}`,
    name,
    windowLabel: `project-${name}`,
    needsAttention: false,
    ...over,
  };
}

function deps(over: Partial<ProjectTabsDeps> = {}): ProjectTabsDeps {
  return {
    screen: "ide",
    loadProject: vi.fn(),
    flushBeforeTeardown: vi.fn().mockResolvedValue(true),
    requestCloseProject: vi.fn().mockResolvedValue(undefined),
    runningOperations: 0,
    ...over,
  };
}

function mount(d: ProjectTabsDeps) {
  return renderHook((props: ProjectTabsDeps) => useProjectTabs(props), { initialProps: d });
}

function setPlatform(platform: string) {
  Object.defineProperty(window.navigator, "platform", { value: platform, configurable: true });
}

beforeEach(() => {
  for (const fn of Object.values(api)) fn.mockReset();
  prefs.loadAppPreferences.mockReset().mockResolvedValue({ theme: "system" });
  prefs.patchAppPreferences.mockReset().mockResolvedValue({ theme: "system" });
  api.listProjectWindows.mockResolvedValue({ windows: [], activeProjectId: null });
  api.listEnvironmentWindows.mockResolvedValue([]);
  api.currentProjectWindow.mockResolvedValue(null);
  api.attachProjectToWindow.mockResolvedValue(undefined);
  api.openProjectAtPath.mockImplementation(async (path: string) => handle(path.split("/").pop() ?? ""));
  api.openProjectWindow.mockResolvedValue({ projectId: "", windowLabel: "", created: true });
  api.activateProjectWindow.mockResolvedValue(undefined);
  api.requestProjectWindowClose.mockResolvedValue(undefined);
  api.closeProject.mockResolvedValue(undefined);
  api.stopEnvironmentProject.mockResolvedValue(undefined);
  api.closeProjectWindow.mockResolvedValue({ lastClosed: false });
  api.appendLogRecords.mockResolvedValue(undefined);
  resetLogBufferForTest();
  resetToasts();
  listeners.changed = null;
  listeners.closeRequested = null;
  listeners.menu.clear();
  setWindowProjectId(null);
  setPlatform("Linux x86_64");
});

afterEach(() => {
  cleanup();
  setWindowProjectId(null);
  resetLogBufferForTest();
});

describe("the list of project tabs", () => {
  it("shows the tabs that the backend publishes, in its order", async () => {
    const { result } = mount(deps());
    await waitFor(() => expect(listeners.changed).not.toBeNull());
    act(() =>
      listeners.changed?.({ windows: [win("a"), win("b")], activeProjectId: "/work/a" }),
    );
    expect(result.current.stripWindows.map((w) => w.name)).toEqual(["a", "b"]);
  });

  it("keeps the needs-attention flag of a background tab", async () => {
    const { result } = mount(deps());
    await waitFor(() => expect(listeners.changed).not.toBeNull());
    act(() =>
      listeners.changed?.({
        windows: [win("a"), win("b", { needsAttention: true })],
        activeProjectId: "/work/a",
      }),
    );
    expect(result.current.stripWindows[1].needsAttention).toBe(true);
  });

  it("PJT-FR-PBQT: gives the strip no tabs on macOS, where the system draws the tab bar", async () => {
    setPlatform("MacIntel");
    const { result } = mount(deps());
    await waitFor(() => expect(listeners.changed).not.toBeNull());
    act(() =>
      listeners.changed?.({ windows: [win("a"), win("b")], activeProjectId: "/work/a" }),
    );
    expect(result.current.stripWindows).toEqual([]);
  });
});

describe("starting the application", () => {
  it("shows the Project picker when no window holds a project, and restores no tab", async () => {
    const d = deps({ screen: "picker" });
    mount(d);
    await waitFor(() => expect(api.currentProjectWindow).toHaveBeenCalled());
    expect(api.openProjectAtPath).not.toHaveBeenCalled();
    expect(d.loadProject).not.toHaveBeenCalled();
  });

  it("mounts the project of a window that was opened for one", async () => {
    api.currentProjectWindow.mockResolvedValue(win("b"));
    const d = deps({ screen: "picker" });
    mount(d);
    await waitFor(() => expect(d.loadProject).toHaveBeenCalled());
    expect(api.openProjectAtPath).toHaveBeenCalledWith("/work/b");
    expect(api.attachProjectToWindow).toHaveBeenCalledWith("/work/b");
  });
});

describe("choosing a project (PJT-FR-GASB)", () => {
  it("opens it in this window at once while this window shows the picker", async () => {
    const d = deps({ screen: "picker" });
    const { result } = mount(d);
    await act(() => result.current.chooseProject(handle("a")));
    expect(api.attachProjectToWindow).toHaveBeenCalledWith("/work/a");
    expect(d.loadProject).toHaveBeenCalled();
    expect(result.current.pending).toBeNull();
  });

  it("asks This tab or New tab while a project is open", async () => {
    const { result } = mount(deps());
    await act(() => result.current.chooseProject(handle("b")));
    expect(result.current.pending?.name).toBe("b");
    expect(api.openProjectAtPath).not.toHaveBeenCalled();
  });

  it("opens a new project window for New tab and leaves this project alone", async () => {
    const d = deps();
    const { result } = mount(d);
    await act(() => result.current.chooseProject(handle("b")));
    await act(() => result.current.answerDialog("new-tab"));
    expect(api.openProjectWindow).toHaveBeenCalledWith("/work/b");
    expect(api.closeProject).not.toHaveBeenCalled();
    expect(d.loadProject).not.toHaveBeenCalled();
  });

  it("replaces the project of this window for This tab, after the write", async () => {
    const d = deps();
    const { result } = mount(d);
    await act(() => result.current.chooseProject(handle("b")));
    await act(() => result.current.answerDialog("this-tab"));
    expect(d.flushBeforeTeardown).toHaveBeenCalled();
    expect(api.closeProject).toHaveBeenCalled();
    expect(api.attachProjectToWindow).toHaveBeenCalledWith("/work/b");
    expect(d.loadProject).toHaveBeenCalled();
  });

  it("TAB-FR-WQPN: lets the strip be saved again when the replacement fails after the write", async () => {
    workspaceSave.releaseWorkspaceSave.mockClear();
    api.openProjectAtPath.mockRejectedValueOnce(new Error("not a project"));
    const d = deps();
    const { result } = mount(d);
    await act(() => result.current.chooseProject(handle("b")));
    await act(() => result.current.answerDialog("this-tab"));
    expect(d.flushBeforeTeardown).toHaveBeenCalled();
    expect(d.loadProject).not.toHaveBeenCalled();
    expect(workspaceSave.releaseWorkspaceSave).toHaveBeenCalledTimes(1);
  });

  it("keeps the project open when a write is blocked on This tab", async () => {
    const d = deps({ flushBeforeTeardown: vi.fn().mockResolvedValue(false) });
    const { result } = mount(d);
    await act(() => result.current.chooseProject(handle("b")));
    await act(() => result.current.answerDialog("this-tab"));
    expect(api.closeProject).not.toHaveBeenCalled();
    expect(api.openProjectAtPath).not.toHaveBeenCalled();
    expect(d.loadProject).not.toHaveBeenCalled();
  });

  it("changes nothing on Cancel", async () => {
    const d = deps();
    const { result } = mount(d);
    await act(() => result.current.chooseProject(handle("b")));
    act(() => result.current.cancelDialog());
    expect(result.current.pending).toBeNull();
    expect(api.openProjectWindow).not.toHaveBeenCalled();
    expect(api.closeProject).not.toHaveBeenCalled();
  });

  it("activates the tab of a project that is open already, whatever the choice", async () => {
    const { result } = mount(deps());
    await waitFor(() => expect(listeners.changed).not.toBeNull());
    act(() =>
      listeners.changed?.({ windows: [win("a"), win("b")], activeProjectId: "/work/a" }),
    );
    await act(() => result.current.chooseProject(handle("b")));
    expect(api.activateProjectWindow).toHaveBeenCalledWith("/work/b");
    expect(result.current.pending).toBeNull();
    expect(api.openProjectWindow).not.toHaveBeenCalled();
  });
});

describe("the Project picker modal (PJT-FR-IOEV)", () => {
  it("opens with the New Tab menu item while a project is open", async () => {
    const { result } = mount(deps());
    await waitFor(() => expect(listeners.menu.has("menu:new-tab")).toBe(true));
    act(() => listeners.menu.get("menu:new-tab")?.());
    expect(result.current.pickerOpen).toBe(true);
  });

  it("does not open over the Project picker window", async () => {
    const { result } = mount(deps({ screen: "picker" }));
    await waitFor(() => expect(listeners.menu.has("menu:new-tab")).toBe(true));
    act(() => listeners.menu.get("menu:new-tab")?.());
    expect(result.current.pickerOpen).toBe(false);
  });

  it("closes when a choice succeeds", async () => {
    const { result } = mount(deps());
    act(() => result.current.openPicker());
    await act(() => result.current.chooseProject(handle("b")));
    await act(() => result.current.answerDialog("new-tab"));
    expect(result.current.pickerOpen).toBe(false);
  });

  it("stays open, with the error, when the choice fails", async () => {
    api.openProjectWindow.mockRejectedValue("not a project");
    const { result } = mount(deps());
    act(() => result.current.openPicker());
    await act(() => result.current.chooseProject(handle("b")));
    await act(() => result.current.answerDialog("new-tab"));
    expect(result.current.pickerOpen).toBe(true);
    expect(result.current.error).toContain("not a project");
  });
});

describe("closing a project tab (PJT-FR-PCCL)", () => {
  it("closes at once when no run is in flight", async () => {
    const d = deps();
    const { result } = mount(d);
    await act(() => result.current.requestClose());
    expect(d.requestCloseProject).toHaveBeenCalledTimes(1);
    expect(result.current.confirmingClose).toBe(false);
  });

  it("asks first when a run is in flight, and stops nothing on Cancel", async () => {
    const d = deps({ runningOperations: 1 });
    const { result } = mount(d);
    await act(() => result.current.requestClose());
    expect(result.current.confirmingClose).toBe(true);
    expect(d.requestCloseProject).not.toHaveBeenCalled();
    act(() => result.current.cancelClose());
    expect(result.current.confirmingClose).toBe(false);
    expect(d.requestCloseProject).not.toHaveBeenCalled();
  });

  it("closes after the confirmation", async () => {
    const d = deps({ runningOperations: 2 });
    const { result } = mount(d);
    await act(() => result.current.requestClose());
    await act(() => result.current.confirmClose());
    expect(d.requestCloseProject).toHaveBeenCalledTimes(1);
  });

  it("runs the close flow when the backend asks this window for it", async () => {
    setWindowProjectId("/work/a");
    const d = deps();
    mount(d);
    await waitFor(() => expect(listeners.closeRequested).not.toBeNull());
    await act(async () => listeners.closeRequested?.("/work/a"));
    expect(d.requestCloseProject).toHaveBeenCalledTimes(1);
  });

  it("ignores a close request for the project of another window", async () => {
    setWindowProjectId("/work/a");
    const d = deps();
    mount(d);
    await waitFor(() => expect(listeners.closeRequested).not.toBeNull());
    await act(async () => listeners.closeRequested?.("/work/b"));
    expect(d.requestCloseProject).not.toHaveBeenCalled();
  });

  it("closes the own tab from the strip with the same flow", async () => {
    setWindowProjectId("/work/a");
    const d = deps();
    const { result } = mount(d);
    await act(async () => result.current.closeTab("/work/a"));
    expect(d.requestCloseProject).toHaveBeenCalledTimes(1);
  });

  it("activates another tab first, then asks its window to close it", async () => {
    setWindowProjectId("/work/a");
    const d = deps();
    const { result } = mount(d);
    await act(async () => result.current.closeTab("/work/b"));
    await waitFor(() => expect(api.requestProjectWindowClose).toHaveBeenCalledWith("/work/b"));
    expect(api.activateProjectWindow).toHaveBeenCalledWith("/work/b");
    expect(d.requestCloseProject).not.toHaveBeenCalled();
  });

  it("activates a tab on a click in the strip", async () => {
    const { result } = mount(deps());
    act(() => result.current.activateTab("/work/b"));
    expect(api.activateProjectWindow).toHaveBeenCalledWith("/work/b");
  });

  it("NTF-FR-TSRL: a tab that cannot be activated shows an Error toast", async () => {
    api.activateProjectWindow.mockRejectedValue(new Error("window_not_found"));
    const { result } = mount(deps());
    act(() => result.current.activateTab("/work/b"));
    await waitFor(() =>
      expect(visibleToasts().find((t) => t.key === PROJECT_TAB_SWITCH_FAILED_KEY)).toMatchObject({
        level: "Error",
        body: "The project tab could not be brought to the front.",
      }),
    );
  });

  it("NTF-FR-TSRL: a project that a tab holds, chosen again and not activated, shows an Error toast", async () => {
    api.activateProjectWindow.mockRejectedValue(new Error("window_not_found"));
    const { result } = mount(deps());
    await waitFor(() => expect(listeners.changed).not.toBeNull());
    act(() => listeners.changed?.({ windows: [win("a"), win("b")], activeProjectId: "/work/a" }));
    await act(() => result.current.chooseProject(handle("b")));
    await waitFor(() =>
      expect(visibleToasts().map((t) => t.key)).toContain(PROJECT_TAB_SWITCH_FAILED_KEY),
    );
  });

  it("NTF-FR-TSRL: a close of another tab that fails shows an Error toast", async () => {
    setWindowProjectId("/work/a");
    api.requestProjectWindowClose.mockRejectedValue(new Error("window_not_found"));
    const { result } = mount(deps());
    await act(async () => result.current.closeTab("/work/b"));
    await waitFor(() =>
      expect(visibleToasts().find((t) => t.key === PROJECT_TAB_CLOSE_FAILED_KEY)).toMatchObject({
        level: "Error",
        body: "The project tab could not be closed.",
      }),
    );
  });

  it("NTF-FR-TSRL: a tab that activates shows no toast", async () => {
    const { result } = mount(deps());
    await act(async () => {
      result.current.activateTab("/work/b");
      // The activation answered, and the handler of its answer ran.
      const answers = api.activateProjectWindow.mock.results;
      await answers[answers.length - 1]?.value;
      await Promise.resolve();
    });
    expect(api.activateProjectWindow).toHaveBeenCalledWith("/work/b");
    expect(visibleToasts()).toEqual([]);
  });
});

describe("countRunsInFlight (PJT-FR-OJZG)", () => {
  const op = (id: string, kind: string) => ({
    id,
    kind,
    label: id,
    state: "running" as const,
    sequence: 1,
  });

  it("counts an agent turn and a graduation run", () => {
    expect(countRunsInFlight([op("a", "agent"), op("g", "graduation")])).toBe(2);
  });

  it("does not count indexing, embeddings, searches or stream updates", () => {
    expect(
      countRunsInFlight([
        op("i", "scan"),
        op("e", "embeddings"),
        op("s", "search"),
        op("u", "stream_update"),
      ]),
    ).toBe(0);
  });
});

function openNewTabModal(result: { current: ReturnType<typeof useProjectTabs> }) {
  act(() => listeners.menu.get("menu:new-tab")?.());
  expect(result.current.pickerOpen).toBe(true);
  expect(result.current.pickerIntent).toBe("new-tab");
}

describe("the New Tab modal (PJT-FR-NWTD)", () => {
  it("PJT-FR-NWTD, PJT-FR-PILG: opens the chosen project in a new tab with no dialog", async () => {
    const d = deps();
    const { result } = mount(d);
    await waitFor(() => expect(listeners.menu.has("menu:new-tab")).toBe(true));
    openNewTabModal(result);
    await act(() => result.current.chooseProject(handle("b")));
    expect(result.current.pending).toBeNull();
    expect(api.openProjectWindow).toHaveBeenCalledWith("/work/b");
    expect(api.closeProject).not.toHaveBeenCalled();
    expect(result.current.pickerOpen).toBe(false);
  });

  it("PJT-FR-NWTD: opens a new tab even while the remembered choice is This tab", async () => {
    prefs.loadAppPreferences.mockResolvedValue({ theme: "system", openProjectBehaviour: "this_tab" });
    const d = deps();
    const { result } = mount(d);
    await waitFor(() => expect(listeners.menu.has("menu:new-tab")).toBe(true));
    openNewTabModal(result);
    await act(() => result.current.chooseProject(handle("b")));
    expect(api.openProjectWindow).toHaveBeenCalledWith("/work/b");
    expect(d.flushBeforeTeardown).not.toHaveBeenCalled();
  });

  it("PJT-FR-NWTD, PJT-FR-ZRZD: activates a project that a tab holds already", async () => {
    const { result } = mount(deps());
    await waitFor(() => expect(listeners.changed).not.toBeNull());
    act(() => listeners.changed?.({ windows: [win("a"), win("b")], activeProjectId: "/work/a" }));
    openNewTabModal(result);
    await act(() => result.current.chooseProject(handle("b")));
    expect(api.activateProjectWindow).toHaveBeenCalledWith("/work/b");
    expect(api.openProjectWindow).not.toHaveBeenCalled();
    expect(result.current.pickerOpen).toBe(false);
  });

  it("PJT-FR-IOEV: Open Another Project… still asks, also after a New Tab modal closed", async () => {
    const { result } = mount(deps());
    await waitFor(() => expect(listeners.menu.has("menu:new-tab")).toBe(true));
    openNewTabModal(result);
    act(() => result.current.closePicker());
    act(() => result.current.openPicker());
    expect(result.current.pickerIntent).toBe("ask");
    await act(() => result.current.chooseProject(handle("b")));
    expect(result.current.pending?.name).toBe("b");
    expect(api.openProjectWindow).not.toHaveBeenCalled();
  });
});

describe("an open in progress (PJT-FR-PNDG)", () => {
  it("PPK-FR-BNXD: asks where a project opens before it is made, and asks once", async () => {
    const { result } = mount(deps());
    act(() => result.current.openPicker());
    let place: unknown = "none";
    await act(async () => {
      void result.current.askPlace("repo").then((answer) => (place = answer));
    });
    expect(result.current.pending).toEqual({ name: "repo", handle: null });
    act(() => result.current.cancelDialog());
    await waitFor(() => expect(place).toBeNull());

    await act(async () => {
      void result.current.askPlace("repo").then((answer) => (place = answer));
    });
    await act(() => result.current.answerDialog("new-tab"));
    await waitFor(() => expect(place).toBe("new-tab"));
    expect(api.openProjectWindow).not.toHaveBeenCalled();

    await act(() => result.current.chooseProject(handle("repo"), "new-tab"));
    expect(result.current.pending).toBeNull();
    expect(api.openProjectWindow).toHaveBeenCalledWith("/work/repo");
  });

  it("PPK-FR-BNXD: asks nothing in New Tab, with a remembered choice, or with no project", async () => {
    const picker = mount(deps({ screen: "picker" }));
    await expect(picker.result.current.askPlace("repo")).resolves.toBe("usual");
    picker.unmount();

    const { result } = mount(deps());
    await waitFor(() => expect(listeners.menu.get("menu:new-tab")).toBeDefined());
    act(() => listeners.menu.get("menu:new-tab")?.());
    await expect(result.current.askPlace("repo")).resolves.toBe("usual");
    act(() => result.current.closePicker());

    prefs.loadAppPreferences.mockResolvedValue({ openProjectBehaviour: "this_tab" });
    await expect(result.current.askPlace("repo")).resolves.toBe("usual");
    expect(result.current.pending).toBeNull();
  });

  it("PJT-FR-PNDG: names the project while it opens, and accepts no second open", async () => {
    let finish!: () => void;
    api.openProjectWindow.mockImplementation(
      () => new Promise((resolve) => (finish = () => resolve({ projectId: "/work/b", windowLabel: "project-1", created: true }))),
    );
    const { result } = mount(deps());
    await waitFor(() => expect(listeners.menu.has("menu:new-tab")).toBe(true));
    openNewTabModal(result);
    let first!: Promise<void>;
    act(() => {
      first = result.current.chooseProject(handle("b"));
    });
    await waitFor(() => expect(result.current.opening).toBe("b"));
    await act(() => result.current.chooseProject(handle("c")));
    expect(api.openProjectWindow).toHaveBeenCalledTimes(1);
    await act(async () => {
      finish();
      await first;
    });
    expect(result.current.opening).toBe("");
    expect(result.current.pickerOpen).toBe(false);
  });

  it("PJT-FR-PNDG, PJT-FR-RMBR: ignores a second choice while a remembered choice is read", async () => {
    const releases: ((v: unknown) => void)[] = [];
    prefs.loadAppPreferences.mockImplementation(
      () => new Promise((resolve) => releases.push(resolve)),
    );
    const { result } = mount(deps());
    let first!: Promise<void>;
    act(() => {
      first = result.current.chooseProject(handle("b"));
    });
    await act(() => result.current.chooseProject(handle("c")));
    await act(async () => {
      for (const release of releases) release({ theme: "system", openProjectBehaviour: "new_tab" });
      await first;
    });
    expect(api.openProjectWindow).toHaveBeenCalledTimes(1);
    expect(api.openProjectWindow).toHaveBeenCalledWith("/work/b");
  });

  it("PJT-FR-PNDG: a failure shows the error and keeps the modal open", async () => {
    api.openProjectWindow.mockRejectedValue(new Error("not a project"));
    const { result } = mount(deps());
    await waitFor(() => expect(listeners.menu.has("menu:new-tab")).toBe(true));
    openNewTabModal(result);
    await act(() => result.current.chooseProject(handle("b")));
    expect(result.current.error).toContain("not a project");
    expect(result.current.pickerOpen).toBe(true);
    expect(result.current.opening).toBe("");
  });
});

describe("the remembered choice (PJT-FR-RMBR)", () => {
  it("PJT-FR-RMBR: a remembered New tab opens a switcher choice in a new tab with no dialog", async () => {
    prefs.loadAppPreferences.mockResolvedValue({ theme: "system", openProjectBehaviour: "new_tab" });
    const d = deps();
    const { result } = mount(d);
    await act(() => result.current.chooseProject(handle("b")));
    expect(result.current.pending).toBeNull();
    expect(api.openProjectWindow).toHaveBeenCalledWith("/work/b");
  });

  it("PJT-FR-RMBR: a remembered This tab replaces the project here with no dialog", async () => {
    prefs.loadAppPreferences.mockResolvedValue({ theme: "system", openProjectBehaviour: "this_tab" });
    const d = deps();
    const { result } = mount(d);
    await act(() => result.current.chooseProject(handle("b")));
    expect(result.current.pending).toBeNull();
    expect(d.flushBeforeTeardown).toHaveBeenCalled();
    expect(api.attachProjectToWindow).toHaveBeenCalledWith("/work/b");
    expect(api.openProjectWindow).not.toHaveBeenCalled();
  });

  it("PJT-FR-GASB, PJT-FR-RMBR: a record with no value asks", async () => {
    prefs.loadAppPreferences.mockResolvedValue({ theme: "system" });
    const { result } = mount(deps());
    await act(() => result.current.chooseProject(handle("b")));
    expect(result.current.pending?.name).toBe("b");
  });

  it("PJT-FR-RMBR: Remember my choice stores the choice before the project opens", async () => {
    const order: string[] = [];
    prefs.patchAppPreferences.mockImplementation(async () => {
      order.push("store");
      return {};
    });
    api.openProjectWindow.mockImplementation(async () => {
      order.push("open");
      return { projectId: "/work/b", windowLabel: "project-1", created: true };
    });
    const { result } = mount(deps());
    await act(() => result.current.chooseProject(handle("b")));
    await act(() => result.current.answerDialog("new-tab", true));
    expect(prefs.patchAppPreferences).toHaveBeenCalledWith({ openProjectBehaviour: "new_tab" });
    expect(order).toEqual(["store", "open"]);
  });

  it("PJT-FR-RMBR: This tab with Remember my choice stores this_tab", async () => {
    const { result } = mount(deps());
    await act(() => result.current.chooseProject(handle("b")));
    await act(() => result.current.answerDialog("this-tab", true));
    expect(prefs.patchAppPreferences).toHaveBeenCalledWith({ openProjectBehaviour: "this_tab" });
  });

  it("PJT-FR-RMBR: a failed store does not stop the open", async () => {
    prefs.patchAppPreferences.mockRejectedValue(new Error("disk full"));
    const { result } = mount(deps());
    await act(() => result.current.chooseProject(handle("b")));
    await act(() => result.current.answerDialog("new-tab", true));
    expect(api.openProjectWindow).toHaveBeenCalledWith("/work/b");
  });

  it("PJT-FR-RMBR, PJT-FR-GASB: no store without the box, and none on Cancel", async () => {
    const { result } = mount(deps());
    await act(() => result.current.chooseProject(handle("b")));
    await act(() => result.current.answerDialog("new-tab"));
    await act(() => result.current.chooseProject(handle("c")));
    act(() => result.current.cancelDialog());
    expect(prefs.patchAppPreferences).not.toHaveBeenCalled();
  });
});

describe("a window that open project window created (PWN-FR-KQZB)", () => {
  it("PWN-FR-KQZB: names its project while it mounts it, then shows the project", async () => {
    api.currentProjectWindow.mockResolvedValue(win("b"));
    const d = deps({ screen: "picker", boot: { name: "b" } });
    const { result } = mount(d);
    expect(result.current.boot).toEqual({ name: "b", environment: null, error: "" });
    await waitFor(() => expect(d.loadProject).toHaveBeenCalled());
    await waitFor(() => expect(result.current.boot).toBeNull());
  });

  it("PWN-FR-KQZB: names the environment that a window of a remote project waits for", async () => {
    api.currentProjectWindow.mockResolvedValue(win("b", { projectId: "remote://b01d/work/b" }));
    api.openProjectAtPath.mockReturnValue(new Promise(() => {}));
    const { result } = mount(deps({ screen: "picker", boot: { name: "b" } }));
    await waitFor(() => expect(result.current.boot?.environment).toBe("b01d"));
  });

  it("PWN-FR-KQZB: shows the failure of the mount, and closes its own entry on request", async () => {
    api.currentProjectWindow.mockResolvedValue(win("b"));
    api.openProjectAtPath.mockRejectedValue(new Error("not a project"));
    const { result } = mount(deps({ screen: "picker", boot: { name: "b" } }));
    await waitFor(() => expect(result.current.boot?.error).toContain("not a project"));
    await act(() => result.current.closeBootWindow());
    expect(api.closeProjectWindow).toHaveBeenCalledWith("/work/b");
    expect(result.current.boot).not.toBeNull();
  });

  it("PWN-FR-KQZB, PWN-FR-QEGI: the last window stays and shows the Project picker", async () => {
    api.currentProjectWindow.mockResolvedValue(win("b"));
    api.openProjectAtPath.mockRejectedValue(new Error("not a project"));
    api.closeProjectWindow.mockResolvedValue({ lastClosed: true });
    const { result } = mount(deps({ screen: "picker", boot: { name: "b" } }));
    await waitFor(() => expect(result.current.boot?.error).not.toBe(""));
    await act(() => result.current.closeBootWindow());
    expect(result.current.boot).toBeNull();
  });

  it("PWN-FR-KQZB: a created window with no entry closes while other project windows are open", async () => {
    api.currentProjectWindow.mockResolvedValue(null);
    api.listProjectWindows.mockResolvedValue({ windows: [win("a")], activeProjectId: "/work/a" });
    const closeWindow = vi.fn().mockResolvedValue(undefined);
    const { result } = mount(deps({ screen: "picker", boot: { name: "b" }, closeWindow }));
    await waitFor(() => expect(closeWindow).toHaveBeenCalledTimes(1));
    expect(result.current.boot).not.toBeNull();
    expect(api.openProjectAtPath).not.toHaveBeenCalled();
  });

  it("PWN-FR-KQZB, PWN-FR-QEGI: the only window with no entry shows the Project picker and stays open", async () => {
    api.currentProjectWindow.mockResolvedValue(null);
    const closeWindow = vi.fn().mockResolvedValue(undefined);
    const { result } = mount(deps({ screen: "picker", boot: { name: "b" }, closeWindow }));
    await waitFor(() => expect(result.current.boot).toBeNull());
    expect(closeWindow).not.toHaveBeenCalled();
    expect(api.openProjectAtPath).not.toHaveBeenCalled();
  });

  it("PWN-FR-KQZB: a window that cannot close shows the Project picker", async () => {
    api.currentProjectWindow.mockResolvedValue(null);
    api.listProjectWindows.mockResolvedValue({ windows: [win("a")], activeProjectId: "/work/a" });
    const closeWindow = vi.fn().mockRejectedValue(new Error("not allowed"));
    const { result } = mount(deps({ screen: "picker", boot: { name: "b" }, closeWindow }));
    await waitFor(() => expect(closeWindow).toHaveBeenCalledTimes(1));
    await waitFor(() => expect(result.current.boot).toBeNull());
  });

  it("PWN-FR-KQZB: a close that throws at once shows the Project picker, not a failure", async () => {
    api.currentProjectWindow.mockResolvedValue(null);
    api.listProjectWindows.mockResolvedValue({ windows: [win("a")], activeProjectId: "/work/a" });
    const closeWindow = vi.fn(() => {
      throw new Error("destroy is missing");
    });
    const { result } = mount(deps({ screen: "picker", boot: { name: "b" }, closeWindow }));
    await waitFor(() => expect(closeWindow).toHaveBeenCalledTimes(1));
    await waitFor(() => expect(result.current.boot).toBeNull());
  });

  it("PWN-FR-KQZB: a list that cannot be read shows the Project picker and closes nothing", async () => {
    api.currentProjectWindow.mockResolvedValue(null);
    api.listProjectWindows.mockRejectedValue(new Error("no list"));
    const closeWindow = vi.fn().mockResolvedValue(undefined);
    const { result } = mount(deps({ screen: "picker", boot: { name: "b" }, closeWindow }));
    await waitFor(() => expect(result.current.boot).toBeNull());
    expect(closeWindow).not.toHaveBeenCalled();
  });

  it("PWN-FR-KQZB: a window that the backend did not create has no loading state", () => {
    const { result } = mount(deps({ screen: "picker" }));
    expect(result.current.boot).toBeNull();
  });
});

describe("Cancel in the open project dialog (PJT-FR-GASB, PPK-FR-KRPD)", () => {
  it("PJT-FR-GASB, PPK-FR-KRPD: returns to the modal of Open Another Project…, and stores nothing", async () => {
    const { result } = mount(deps());
    act(() => result.current.openPicker());
    await act(() => result.current.chooseProject(handle("b")));
    expect(result.current.pending?.name).toBe("b");
    act(() => result.current.cancelDialog());
    expect(result.current.pending).toBeNull();
    expect(result.current.pickerOpen).toBe(true);
    expect(result.current.pickerIntent).toBe("ask");
    expect(prefs.patchAppPreferences).not.toHaveBeenCalled();
    expect(api.openProjectWindow).not.toHaveBeenCalled();
  });
});

describe("New Tab while a project choice is open (PJT-FR-PILG)", () => {
  async function ready() {
    const r = mount(deps());
    await waitFor(() => expect(listeners.menu.has("menu:new-tab")).toBe(true));
    return r;
  }

  it("PJT-FR-PILG: does nothing while the modal of Open Another Project… shows", async () => {
    const { result } = await ready();
    act(() => result.current.openPicker());
    act(() => listeners.menu.get("menu:new-tab")?.());
    expect(result.current.pickerIntent).toBe("ask");
    await act(() => result.current.chooseProject(handle("b")));
    expect(result.current.pending?.name).toBe("b");
    expect(api.openProjectWindow).not.toHaveBeenCalled();
  });

  it("PJT-FR-PILG: does nothing while the open project dialog shows", async () => {
    const { result } = await ready();
    await act(() => result.current.chooseProject(handle("b")));
    expect(result.current.pending?.name).toBe("b");
    act(() => listeners.menu.get("menu:new-tab")?.());
    expect(result.current.pickerOpen).toBe(false);
    expect(result.current.pickerIntent).toBe("ask");
  });

  it("PJT-FR-PILG, PJT-FR-PNDG: does nothing while an open is in progress", async () => {
    const releases: ((v: unknown) => void)[] = [];
    api.openProjectWindow.mockImplementation(() => new Promise((resolve) => releases.push(resolve)));
    prefs.loadAppPreferences.mockResolvedValue({ theme: "system", openProjectBehaviour: "new_tab" });
    const { result } = await ready();
    let first!: Promise<void>;
    act(() => {
      first = result.current.chooseProject(handle("b"));
    });
    await waitFor(() => expect(result.current.opening).toBe("b"));
    act(() => listeners.menu.get("menu:new-tab")?.());
    expect(result.current.pickerOpen).toBe(false);
    await act(async () => {
      for (const release of releases) release({ projectId: "/work/b", windowLabel: "project-1", created: true });
      await first;
    });
  });

  it("PJT-FR-PILG: opens the modal again once the choice is over", async () => {
    const { result } = await ready();
    await act(() => result.current.chooseProject(handle("b")));
    act(() => result.current.cancelDialog());
    act(() => listeners.menu.get("menu:new-tab")?.());
    expect(result.current.pickerOpen).toBe(true);
    expect(result.current.pickerIntent).toBe("new-tab");
  });
});

describe("a window in a macOS tab group (PJT-FR-QFRM)", () => {
  it("PJT-FR-QFRM: is in a tab group on macOS while another project window is open", async () => {
    setPlatform("MacIntel");
    const { result } = mount(deps());
    await waitFor(() => expect(listeners.changed).not.toBeNull());
    act(() => listeners.changed?.({ windows: [win("a")], activeProjectId: "/work/a" }));
    expect(result.current.inTabGroup()).toBe(false);
    act(() => listeners.changed?.({ windows: [win("a"), win("b")], activeProjectId: "/work/a" }));
    expect(result.current.inTabGroup()).toBe(true);
  });

  it("PJT-FR-QFRM: is never in a tab group on Windows and Linux", async () => {
    setPlatform("Linux x86_64");
    const { result } = mount(deps());
    await waitFor(() => expect(listeners.changed).not.toBeNull());
    act(() => listeners.changed?.({ windows: [win("a"), win("b")], activeProjectId: "/work/a" }));
    expect(result.current.inTabGroup()).toBe(false);
  });
});

describe("each condition of the New Tab guard (PJT-FR-PILG)", () => {
  async function ready() {
    const r = mount(deps());
    await waitFor(() => expect(listeners.menu.has("menu:new-tab")).toBe(true));
    return r;
  }

  it("PJT-FR-PILG, PJT-FR-PNDG: an open in a new tab from the dialog holds New Tab", async () => {
    const releases: ((v: unknown) => void)[] = [];
    api.openProjectWindow.mockImplementation(() => new Promise((resolve) => releases.push(resolve)));
    const { result } = await ready();
    await act(() => result.current.chooseProject(handle("b")));
    let answer!: Promise<void>;
    act(() => {
      answer = result.current.answerDialog("new-tab");
    });
    await waitFor(() => expect(result.current.opening).toBe("b"));
    act(() => listeners.menu.get("menu:new-tab")?.());
    expect(result.current.pickerOpen).toBe(false);
    await act(async () => {
      for (const release of releases) release({ projectId: "/work/b", windowLabel: "project-1", created: true });
      await answer;
    });
  });

  it("PJT-FR-PILG: reading the remembered choice holds New Tab", async () => {
    const releases: ((v: unknown) => void)[] = [];
    prefs.loadAppPreferences.mockImplementation(() => new Promise((resolve) => releases.push(resolve)));
    const { result } = await ready();
    let choice!: Promise<void>;
    act(() => {
      choice = result.current.chooseProject(handle("b"));
    });
    await waitFor(() => expect(releases.length).toBe(1));
    act(() => listeners.menu.get("menu:new-tab")?.());
    expect(result.current.pickerOpen).toBe(false);
    await act(async () => {
      for (const release of releases) release({ theme: "system" });
      await choice;
    });
  });

  it("PJT-FR-PILG, PJT-FR-PNDG: a This tab replace holds New Tab and a second choice", async () => {
    const releases: ((v: boolean) => void)[] = [];
    const d = deps({
      flushBeforeTeardown: vi.fn(() => new Promise<boolean>((resolve) => releases.push(resolve))),
    });
    const { result } = mount(d);
    await waitFor(() => expect(listeners.menu.has("menu:new-tab")).toBe(true));
    await act(() => result.current.chooseProject(handle("b")));
    let answer!: Promise<void>;
    act(() => {
      answer = result.current.answerDialog("this-tab");
    });
    await waitFor(() => expect(releases.length).toBe(1));
    act(() => listeners.menu.get("menu:new-tab")?.());
    expect(result.current.pickerOpen).toBe(false);
    await act(() => result.current.chooseProject(handle("c")));
    expect(result.current.pending).toBeNull();
    await act(async () => {
      for (const release of releases) release(true);
      await answer;
    });
    expect(api.attachProjectToWindow).toHaveBeenCalledWith("/work/b");
    expect(api.attachProjectToWindow).not.toHaveBeenCalledWith("/work/c");
  });
});

describe("restoresGeometry (PJT-FR-QFRM, PWN-FR-XGTO)", () => {
  it("PJT-FR-QFRM, PWN-FR-XGTO: restores only outside a macOS tab group", () => {
    expect(restoresGeometry({ created: false, mac: true, inTabGroup: false })).toBe(true);
    expect(restoresGeometry({ created: false, mac: true, inTabGroup: true })).toBe(false);
    expect(restoresGeometry({ created: true, mac: true, inTabGroup: false })).toBe(false);
    expect(restoresGeometry({ created: true, mac: false, inTabGroup: false })).toBe(true);
    expect(restoresGeometry({ created: false, mac: false, inTabGroup: false })).toBe(true);
  });
});

describe("the remote projects of the last quit (RNC-FR-REOP)", () => {
  const LAST = ["remote://b01d/work/a", "remote://b01d/work/b"];

  it("RNC-FR-REOP: the first one opens in this window, and each other one in its own", async () => {
    api.listEnvironmentWindows.mockResolvedValue(LAST);
    const d = deps({ screen: "picker" });
    const { result } = mount(d);
    await waitFor(() => expect(d.loadProject).toHaveBeenCalledTimes(1));
    expect(api.openProjectAtPath).toHaveBeenCalledWith(LAST[0]);
    expect(api.openProjectWindow.mock.calls).toEqual([[LAST[1]]]);
    await waitFor(() => expect(result.current.boot).toBeNull());
  });

  it("RNU-FR-LOST: a project that did not open again opens at the next try", async () => {
    api.listEnvironmentWindows.mockResolvedValue([LAST[0]]);
    api.openProjectAtPath.mockRejectedValueOnce("host_key_mismatch: Another key.");
    const d = deps({ screen: "picker" });
    const { result } = mount(d);
    await waitFor(() => expect(result.current.boot?.error).toContain("Another key."));
    await act(() => result.current.retryBoot());
    expect(d.loadProject).toHaveBeenCalledTimes(1);
    expect(result.current.boot).toBeNull();
  });

  it("RNC-FR-REOP: an application with a project window opens none again", async () => {
    api.listEnvironmentWindows.mockResolvedValue(LAST);
    api.listProjectWindows.mockResolvedValue({ windows: [win("c")], activeProjectId: null });
    mount(deps({ screen: "picker" }));
    await waitFor(() => expect(api.listProjectWindows).toHaveBeenCalled());
    await act(async () => {});
    expect(api.openProjectAtPath).not.toHaveBeenCalled();
    expect(api.openProjectWindow).not.toHaveBeenCalled();
  });
});

describe("a project that moved (PMV-FR-HILL)", () => {
  const THERE = "remote://b01d/home/me/acme";

  it.each([
    ["/Users/me/acme", THERE, () => api.closeProject, ["/Users/me/acme"]],
    [THERE, "/Users/me/acme", () => api.stopEnvironmentProject, ["b01d", "/home/me/acme"]],
  ])("PMV-FR-HILL, PMV-FR-IJQH: from %s it opens on the destination, and then the source closes", async (source, target, closes, args) => {
    setWindowProjectId(source);
    const d = deps();
    const { result } = mount(d);
    await act(() => result.current.moveHere(target));
    const order = [api.openProjectAtPath, closes(), api.attachProjectToWindow].map(
      (mock) => mock.mock.invocationCallOrder[0],
    );
    expect(order).toEqual([...order].sort((a, b) => a - b));
    expect(closes()).toHaveBeenCalledWith(...args);
    expect(d.loadProject).toHaveBeenCalledTimes(1);
    expect(getWindowProjectId()).toBe(target);
  });

  it("PMV-FR-HILL: a destination that does not open keeps the source open here", async () => {
    setWindowProjectId("/Users/me/acme");
    api.openProjectAtPath.mockRejectedValue("environment_failed: No answer.");
    const d = deps();
    const { result } = mount(d);
    await act(() => expect(result.current.moveHere(THERE)).rejects.toContain("No answer."));
    expect(api.closeProject).not.toHaveBeenCalled();
    expect(d.loadProject).not.toHaveBeenCalled();
    expect(getWindowProjectId()).toBe("/Users/me/acme");
    expect(workspaceSave.releaseWorkspaceSave).toHaveBeenCalled();
  });
});
