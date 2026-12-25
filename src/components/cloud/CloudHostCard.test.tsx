import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { CloudHost, ProjectMove } from "../../types";

const api = vi.hoisted(() => ({
  listCloudHosts: vi.fn(),
  onCloudHostsChanged: vi.fn(),
  startCloudHost: vi.fn(),
  stopCloudHost: vi.fn(),
  resizeCloudHost: vi.fn(),
  setCloudHostIdleStop: vi.fn(),
  checkCloudHostWork: vi.fn(),
  deleteCloudHost: vi.fn(),
  forgetCloudHost: vi.fn(),
  continueCloudHostCreation: vi.fn(),
  findHostOffers: vi.fn(),
  listComputeProviders: vi.fn(),
  listRecentProjects: vi.fn(),
  environmentStatus: vi.fn(),
  startProjectMove: vi.fn(),
  cancelProjectMove: vi.fn(),
  onProjectMoveChanged: vi.fn(),
  openProjectWindow: vi.fn(),
  retryEnvironment: vi.fn(),
  disconnectEnvironment: vi.fn(),
  openSettingsWindow: vi.fn(),
  findLaptopCopy: vi.fn(),
  appendLogRecords: vi.fn(),
}));
vi.mock("../../api", () => api);

import { setWindowProjectId } from "../../api/invoke";
import { resetLogBufferForTest } from "../../logging";
import { resetCloudHostsForTest } from "../../state/cloudHosts";
import { cloudHost, hostOffer, idleOffer } from "../../test/cloudHostFixtures";
import { awsProvider } from "../../test/computeFixtures";
import { environment } from "../environments/testEnvironment";
import { CloudHostCard, OtherVms } from "./CloudHostCard";
import { VmLine, vmTrouble, type VmTrouble } from "./VmLine";

const button = (name: string | RegExp) => screen.getByRole("button", { name });
const press = async (name: string | RegExp) => userEvent.click(await screen.findByRole("button", { name }));
const moved = (project: string, over: Partial<ProjectMove>): ProjectMove => ({
  project,
  to: "laptop",
  step: "open",
  waits: false,
  ...over,
});

beforeEach(() => {
  resetCloudHostsForTest();
  resetLogBufferForTest();
  for (const mock of Object.values(api)) mock.mockReset().mockResolvedValue(undefined);
  api.listCloudHosts.mockResolvedValue([]);
  api.listComputeProviders.mockResolvedValue([awsProvider()]);
  api.listRecentProjects.mockResolvedValue([
    { name: "acme", path: "remote://c10d/home/s/acme" },
    { name: "other", path: "/Users/me/other" },
  ]);
  api.environmentStatus.mockResolvedValue({ openProjects: ["/home/s/acme", "/home/s/widgets"] });
});
afterEach(() => {
  cleanup();
  setWindowProjectId(null);
  resetCloudHostsForTest();
  resetLogBufferForTest();
});

/** Answer each move at once, as `end` says. */
function movesEnd(end: (project: string) => Partial<ProjectMove>) {
  let tell: (move: ProjectMove) => void = () => {};
  api.onProjectMoveChanged.mockImplementation(async (handler: (move: ProjectMove) => void) => {
    tell = handler;
    return () => {};
  });
  api.startProjectMove.mockImplementation(async (project: string) => {
    act(() => tell(moved(project, end(project))));
  });
}

describe("the card of a cloud host", () => {
  it("RNU-FR-JOLB: shows the machine and its price, and stops it. A run that works asks first", async () => {
    render(<CloudHostCard host={cloudHost()} />);
    expect(await screen.findByText("Amazon, Frankfurt")).toBeVisible();
    expect(screen.getByText("8 CPUs, 32 GB, 100 GB disk")).toBeVisible();
    await userEvent.click(screen.getByRole("switch", { name: "Stop when idle" }));
    expect(api.setCloudHostIdleStop).toHaveBeenCalledWith("clh-1", false);

    api.stopCloudHost.mockRejectedValueOnce("host_busy: A run works in acme.");
    await press("Stop");
    expect(await screen.findByRole("alert")).toHaveTextContent("A run works in acme.");
    await press("Stop anyway");
    expect(api.stopCloudHost.mock.calls).toEqual([["clh-1"], ["clh-1", true]]);
  });

  it.each<[string, Partial<CloudHost>, string[]]>([
    ["stopped", { state: "stopped" }, ["Start", "Change size…", "Move projects back…", "Delete VM…"]],
    ["gone", { state: "gone" }, ["Remove from this computer"]],
  ])("RNU-FR-JOLB, CLH-FR-PFCG: a VM that is %s has its own acts", async (_, over, names) => {
    render(<CloudHostCard host={cloudHost(over)} />);
    await screen.findByText("Amazon, Frankfurt");
    expect(screen.getAllByRole("button").map((one) => one.textContent)).toEqual(names);
    await press(names[0]);
    expect(over.state === "gone" ? api.forgetCloudHost : api.startCloudHost).toHaveBeenCalledWith("clh-1");
  });

  it("RNU-FR-OZZP: a half made VM continues, and a VM with no record can only be deleted", async () => {
    const offer = hostOffer();
    api.listCloudHosts.mockResolvedValue([
      cloudHost(),
      cloudHost({ id: "half", name: "half", environment: undefined, state: "incomplete", offer }),
      cloudHost({ id: "lost", name: "lost", environment: undefined, unrecorded: true, offer }),
    ]);
    render(<OtherVms />);
    const half = await screen.findByRole("region", { name: "half" });
    await userEvent.click(within(half).getByRole("button", { name: "Continue" }));
    expect(api.continueCloudHostCreation).toHaveBeenCalledWith("half");
    const lost = screen.getByRole("region", { name: "lost" });
    expect(lost).toHaveTextContent("this computer has no record of it. It costs EUR 0.0360/h.");
    expect(within(lost).queryByRole("button", { name: "Continue" })).toBeNull();
    // The one with an environment is on the card of that environment.
    expect(screen.queryByRole("region", { name: "acme-vm" })).toBeNull();
    await userEvent.click(within(lost).getByRole("button", { name: "Delete VM…" }));
    // It can be of another computer, so nobody here knows its work.
    expect(await screen.findByRole("alert")).toHaveTextContent("could not read all work on lost");
    await press("Delete VM and work");
    expect(api.deleteCloudHost).toHaveBeenCalledWith("lost");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await userEvent.click(within(half).getByRole("button", { name: "Delete VM…" }));
    await press("Delete VM");
    expect(api.deleteCloudHost).toHaveBeenLastCalledWith("half");
    expect(api.checkCloudHostWork).not.toHaveBeenCalled();
  });
});

describe("another size", () => {
  it("RNU-FR-HAUO, CLH-FR-XIFK: shows the other sizes with both prices, and a run that works asks first", async () => {
    const bigger = idleOffer({ serverType: "m7i.4xlarge", cores: 16, memoryGb: 64, hourly: 0.966 });
    api.findHostOffers.mockResolvedValue([
      { providerId: "cp-aws", label: "Amazon", offers: [idleOffer(), bigger] },
    ]);
    render(<CloudHostCard host={cloudHost()} />);
    await press("Change size…");
    const dialog = screen.getByRole("dialog", { name: "Change the size of acme-vm" });
    const rows = await within(dialog).findAllByRole("radio");
    // The size of now is no change.
    expect(rows).toHaveLength(1);
    expect(dialog).toHaveTextContent("now USD 0.48/h");
    expect(within(dialog).queryByLabelText("Processor")).toBeNull();
    // A disk cannot shrink, so its slider starts at the disk of now.
    expect(within(dialog).getByRole("slider", { name: /^Disk/ })).toHaveValue("0");
    const need = { cpus: 8, memoryGb: 32, diskGb: 100, area: "", architecture: "amd64" };
    expect(api.findHostOffers).toHaveBeenCalledWith(need, "clh-1");

    api.resizeCloudHost.mockRejectedValueOnce("host_busy: A run works in acme.");
    await press("Change to USD 0.97/h");
    expect(await within(dialog).findByRole("alert")).toHaveTextContent("A run works in acme.");
    await press("Change anyway, USD 0.97/h");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(api.resizeCloudHost.mock.calls).toEqual([["clh-1", bigger, false], ["clh-1", bigger, true]]);
  });
});

describe("the end of a cloud host", () => {
  const project = (name: string) => ({ name, path: `/home/s/${name}`, commits: 2, uncommitted: 0, records: 0, stashes: 0 });
  const WORK = { known: true, working: [], projects: [project("acme")] };

  it("RNU-FR-EVGR: names the work that is only there, brings each project back, and then deletes", async () => {
    // This laptop does not know the last one.
    api.checkCloudHostWork
      .mockResolvedValueOnce({ ...WORK, projects: [project("acme"), project("hidden")] })
      .mockResolvedValue({ ...WORK, projects: [] });
    movesEnd((project) => ({ opened: { project: project.replace("remote://c10d/home/s", "/Users/me"), left: [] } }));
    render(<CloudHostCard host={cloudHost()} />);
    await press("Delete VM…");
    expect(await screen.findAllByText("2 commits that are not pushed")).toHaveLength(2);
    await press("Move back, then delete");
    await waitFor(() => expect(api.deleteCloudHost).toHaveBeenCalledWith("clh-1"));
    expect(api.startProjectMove.mock.calls).toEqual([
      ["remote://c10d/home/s/acme", "laptop"],
      ["remote://c10d/home/s/widgets", "laptop"],
      ["remote://c10d/home/s/hidden", "laptop"],
    ]);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("RNU-FR-EVGR, CLH-FR-CDLH: work that a move leaves there keeps the VM", async () => {
    const left = { ...project("acme"), commits: 0, uncommitted: 3 };
    api.checkCloudHostWork
      .mockResolvedValueOnce(WORK)
      .mockResolvedValueOnce({ ...WORK, projects: [left] })
      .mockResolvedValue({ ...WORK, projects: [] });
    movesEnd(() => ({ opened: { project: "/Users/me/acme", left: [] } }));
    render(<CloudHostCard host={cloudHost()} />);
    await press("Delete VM…");
    await press("Move back, then delete");
    expect(await screen.findByText(/still has work that did not move/)).toBeVisible();
    expect(screen.getByText("3 files not committed")).toBeVisible();
    expect(api.deleteCloudHost).not.toHaveBeenCalled();
    // The author committed the files there, so only that project moves again.
    api.startProjectMove.mockClear();
    await press("Move back, then delete");
    await waitFor(() => expect(api.deleteCloudHost).toHaveBeenCalledWith("clh-1"));
    expect(api.startProjectMove.mock.calls).toEqual([["remote://c10d/home/s/acme", "laptop"]]);
  });

  it("RNU-FR-EVGR: a cancel that comes after the last move keeps the VM", async () => {
    api.checkCloudHostWork.mockResolvedValueOnce(WORK).mockResolvedValue({ ...WORK, projects: [] });
    api.environmentStatus.mockResolvedValue({ openProjects: ["/home/s/acme"] });
    let tell: (move: ProjectMove) => void = () => {};
    api.onProjectMoveChanged.mockImplementation(async (handler: (move: ProjectMove) => void) => {
      tell = handler;
      return () => {};
    });
    render(<CloudHostCard host={cloudHost()} />);
    await press("Delete VM…");
    await press("Move back, then delete");
    await waitFor(() => expect(api.startProjectMove).toHaveBeenCalled());
    await press("Cancel");
    const acme = "remote://c10d/home/s/acme";
    act(() => tell(moved(acme, { opened: { project: "/Users/me/acme", left: [] } })));
    await waitFor(() => expect(api.checkCloudHostWork).toHaveBeenCalledTimes(2));
    expect(await screen.findByText("Is on this computer")).toBeVisible();
    await waitFor(() => expect(button("Delete VM")).not.toHaveAttribute("aria-disabled", "true"));
    expect(api.deleteCloudHost).not.toHaveBeenCalled();
  });

  it("RNU-FR-EVGR: a project that does not move keeps the VM", async () => {
    api.checkCloudHostWork.mockResolvedValue(WORK);
    movesEnd((project) =>
      project.endsWith("acme")
        ? { failure: { code: "move_blocked", message: "Not yet.", blockers: [{ kind: "factory" }] } }
        : { opened: { project: "/Users/me/widgets", left: [] } },
    );
    render(<CloudHostCard host={cloudHost()} />);
    await press("Delete VM…");
    await press("Move back, then delete");
    expect(await screen.findByText("Did not move: Not yet. The Factory is on.")).toBeVisible();
    expect(await screen.findByText("Is on this computer")).toBeVisible();
    expect(api.deleteCloudHost).not.toHaveBeenCalled();
    await press("Open widgets");
    expect(api.openProjectWindow).toHaveBeenCalledWith("/Users/me/widgets");
  });

  it("RNU-FR-EVGR, CLH-FR-CDLH: where the host cannot say all its work, a move back deletes nothing", async () => {
    api.checkCloudHostWork.mockResolvedValue({ ...WORK, known: false });
    api.environmentStatus.mockRejectedValue("environment_failed: No answer.");
    movesEnd(() => ({ opened: { project: "/Users/me/acme", left: [] } }));
    render(<CloudHostCard host={cloudHost()} />);
    await press("Delete VM…");
    await press("Move back, then delete");
    expect(await screen.findByText(/acme-vm can have more, so it is not deleted/)).toBeVisible();
    expect(api.deleteCloudHost).not.toHaveBeenCalled();
  });

  it("RNU-FR-EVGR, CLH-FR-CDLH: work that is not known is said, and a delete that fails keeps the dialog", async () => {
    api.checkCloudHostWork.mockResolvedValue({ known: false, projects: [], working: [] });
    api.deleteCloudHost.mockRejectedValue("login_required: Sign in again.");
    render(<CloudHostCard host={cloudHost({ state: "stopped" })} />);
    await press("Delete VM…");
    expect(await screen.findByRole("alert")).toHaveTextContent("acme-vm is stopped, so it is not known");
    await press("Delete VM and work");
    expect(await screen.findByText("Sign in again.")).toBeVisible();
    expect(button("Delete VM and work")).toBeEnabled();
  });
});

describe("the line of a window whose VM has no connection", () => {
  const failure = (code: string) => ({ code, message: "Why.", fatal: true });

  it.each<[string, Parameters<typeof environment>[0], Partial<CloudHost>, VmTrouble | null]>([
    ["it starts", { state: "reconnecting", step: "start_machine" }, {}, "starts"],
    ["another laptop act starts it", { state: "reconnecting" }, { state: "starting" }, "starts"],
    ["the sign-in ended", { state: "failed", failure: failure("login_required") }, {}, "author"],
    ["the vendor is full", { state: "reconnecting", failure: failure("capacity_unavailable") }, {}, "capacity"],
    ["it is gone", { state: "failed", failure: failure("machine_destroyed") }, {}, "gone"],
    ["the author stopped it", { state: "disconnected" }, { state: "stopped" }, "stopped"],
    ["the network is away", { state: "reconnecting" }, {}, null],
  ])("RNU-FR-RCLK: %s", (_, over, host, expected) => {
    expect(vmTrouble(environment(over), cloudHost(host))).toBe(expected);
  });

  it("RNU-FR-RCLK, PMV-FR-EMHX: each cause has its act", async () => {
    setWindowProjectId("remote://b01d/home/me/acme");
    api.findLaptopCopy.mockResolvedValue("/Users/me/acme");
    const line = (trouble: VmTrouble, code = "") => (
      <VmLine
        environment={environment({ name: "acme-vm", failure: code ? failure(code) : null })}
        host={cloudHost()}
        trouble={trouble}
        nowMs={0}
      />
    );
    const { rerender } = render(line("starts"));
    expect(screen.getByRole("status")).toHaveTextContent(
      "acme-vm was stopped. It starts now, and this window connects by itself.",
    );
    fireEvent.click(button("Cancel"));
    expect(api.disconnectEnvironment).toHaveBeenCalledWith("b01d");
    rerender(line("author", "login_required"));
    expect(button("Sign in again: acme-vm")).toBeEnabled();
    rerender(line("capacity", "capacity_unavailable"));
    fireEvent.click(button("Try now"));
    expect(api.retryEnvironment).toHaveBeenCalledWith("b01d");
    fireEvent.click(button("Change the size…"));
    expect(api.openSettingsWindow).toHaveBeenCalledWith("global/environments");
    rerender(line("gone"));
    await press("Open the local copy");
    expect(api.findLaptopCopy).toHaveBeenCalledWith("remote://b01d/home/me/acme");
    expect(api.openProjectWindow).toHaveBeenCalledWith("/Users/me/acme");
    await press("Remove the VM from the list");
    expect(api.forgetCloudHost).toHaveBeenCalledWith("clh-1");
  });
});
