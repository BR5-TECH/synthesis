/**
 * The Factory section of Project settings (`SET-project-settings.md`
 * SET-FR-XYRT, SET-FR-TSGN, SET-FR-CJXN, SET-FR-QCAQ, SET-FR-YPVJ, SET-FR-KEHU,
 * SET-FR-IGPE).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
const dialogOpen = vi.fn();
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: (...args: unknown[]) => dialogOpen(...args) }));

import { FactorySettingsSection, HLD_OUTSIDE_PROJECT } from "./FactorySettingsSection";
import { resetLogBufferForTest } from "../logging";
import { factoryState, settings } from "../test/factoryFixtures";
import type { FactorySettings, ProjectAgent } from "../types";

let stored: FactorySettings;
let handlers: Record<string, (args: Record<string, unknown>) => unknown>;

const agent = (id: string, nickname: string, scope: "project" | "personal" | "remote") =>
  ({ agent: { id, nickname }, scope, availability: "ready" }) as unknown as ProjectAgent;

const writes = () =>
  invokeMock.mock.calls.filter((c) => c[0] === "set_factory_settings").map((c) => (c[1] as { settings: FactorySettings }).settings);

beforeEach(() => {
  resetLogBufferForTest();
  stored = settings({ hldPaths: null });
  dialogOpen.mockReset();
  handlers = {};
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string, args: Record<string, unknown> = {}) => {
    if (handlers[cmd]) return Promise.resolve().then(() => handlers[cmd](args));
    switch (cmd) {
      case "append_log_records":
        return Promise.resolve();
      case "get_factory_settings":
        return Promise.resolve(stored);
      case "set_factory_settings":
        stored = args.settings as FactorySettings;
        return Promise.resolve(stored);
      case "list_project_agents":
        // AGT-FR-ELJX: the remote agent is in no role select.
        return Promise.resolve([agent("a1", "planner", "project"), agent("remote:a:c", "polyglot", "remote")]);
      case "list_personal_agents":
        return Promise.resolve([agent("a2", "foreman", "personal")]);
      default:
        return Promise.reject(new Error(`unexpected command ${cmd}`));
    }
  });
});
afterEach(cleanup);

const renderSection = () => render(<FactorySettingsSection contentRoot="/proj" />);

describe("FactorySettingsSection", () => {
  it("SET-FR-XYRT: reads the settings on mount and shows the seven groups in order", async () => {
    renderSection();
    const root = await screen.findByTestId("factory-settings");
    expect(invokeMock.mock.calls.filter((c) => c[0] === "get_factory_settings")).toHaveLength(1);
    expect([...root.querySelectorAll("[data-setting]")].map((c) => c.getAttribute("data-testid"))).toEqual([
      "factory-autonomy-group",
      "factory-merge-group",
      "factory-hld-group",
      "factory-components-group",
      "factory-roles-group",
      "factory-maintainer-group",
      "factory-proof-group",
    ]);
  });

  it("SET-FR-XYRT: a refused read shows the error", async () => {
    handlers.get_factory_settings = () => Promise.reject({ code: "no_project_open", message: "No project is open." });
    renderSection();
    expect(await screen.findByRole("alert")).toHaveTextContent("No project is open.");
  });

  it("SET-FR-TSGN: three levels, Step by step selected; a change persists at once with the project scope", async () => {
    handlers.set_factory_autonomy = () => factoryState({ autonomy: { project: "next_gate", items: [] } });
    renderSection();
    const step = await screen.findByRole("radio", { name: "Step by step" });
    expect(step).toBeChecked();
    expect(screen.getByRole("radio", { name: "Batch" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("radio", { name: "Run to next gate" }));
    expect(invokeMock.mock.calls.find((c) => c[0] === "set_factory_autonomy")?.[1]).toEqual({
      scope: { kind: "project" },
      level: "next_gate",
    });
    await waitFor(() => expect(screen.getByRole("radio", { name: "Run to next gate" })).toBeChecked());
  });

  it("SET-FR-PIPZ: Merge stores the rule of the project, and a refusal keeps the old one", async () => {
    handlers.set_factory_merge_rule = () => factoryState({ mergeRule: { project: "when_green", features: [] } });
    renderSection();
    const green = await screen.findByRole("radio", { name: "Merge when green" });
    expect(screen.getByRole("radio", { name: "Ask me" })).toBeChecked();
    await userEvent.click(green);
    await waitFor(() => expect(green).toBeChecked());
    expect(invokeMock.mock.calls.find((c) => c[0] === "set_factory_merge_rule")?.[1]).toEqual({ scope: { kind: "project" }, rule: "when_green" });
    handlers.set_factory_merge_rule = () => Promise.reject({ code: "no_project_open", message: "No project is open." });
    await userEvent.click(screen.getByRole("radio", { name: "Ask me" }));
    expect(await screen.findByTestId("factory-error-mergeRule")).toHaveTextContent("merge: No project is open.");
    expect(green).toBeChecked();
  });

  it("SET-FR-IGPE: a refused level keeps the level and shows the error with the key", async () => {
    handlers.set_factory_autonomy = () => Promise.reject({ code: "no_project_open", message: "No project is open." });
    renderSection();
    await userEvent.click(await screen.findByRole("radio", { name: "Batch" }));
    expect(await screen.findByTestId("factory-error-autonomy")).toHaveTextContent("autonomy: No project is open.");
    expect(screen.getByRole("radio", { name: "Step by step" })).toBeChecked();
  });

  it("SET-FR-CJXN: an unset list states the default; Add stores the project-relative path; Remove stores the rest", async () => {
    renderSection();
    expect(await screen.findByTestId("factory-hld-default")).toHaveTextContent("docs/HLD.md");
    dialogOpen.mockResolvedValueOnce("/proj/docs/HLD.md");
    await userEvent.click(screen.getByRole("button", { name: "Add HLD file…" }));
    await waitFor(() => expect(writes()).toHaveLength(1));
    expect(writes()[0].hldPaths).toEqual(["docs/HLD.md"]);
    expect(await screen.findByText("docs/HLD.md")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Remove docs/HLD.md" }));
    await waitFor(() => expect(writes()).toHaveLength(2));
    expect(writes()[1].hldPaths).toEqual([]);
  });

  it("SET-FR-CJXN: a file outside the project, a cancelled picker, and a path already listed write nothing", async () => {
    stored = settings({ hldPaths: ["docs/HLD.md"] });
    renderSection();
    await screen.findByText("docs/HLD.md");
    dialogOpen.mockResolvedValueOnce("/elsewhere/HLD.md");
    await userEvent.click(screen.getByRole("button", { name: "Add HLD file…" }));
    expect(await screen.findByTestId("factory-error-hldPaths")).toHaveTextContent(HLD_OUTSIDE_PROJECT);
    dialogOpen.mockResolvedValueOnce(null);
    await userEvent.click(screen.getByRole("button", { name: "Add HLD file…" }));
    dialogOpen.mockResolvedValueOnce("/proj/docs/HLD.md");
    await userEvent.click(screen.getByRole("button", { name: "Add HLD file…" }));
    await waitFor(() => expect(dialogOpen).toHaveBeenCalledTimes(3));
    expect(writes()).toHaveLength(0);
  });

  it("SET-FR-QCAQ: the statement, and add, edit, and remove of a component", async () => {
    renderSection();
    const group = await screen.findByTestId("factory-components-group");
    expect(group).toHaveTextContent("A component only filters the Factory. It changes no rule.");
    await userEvent.click(within(group).getByRole("button", { name: "Add component" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Component name" }), "server");
    await userEvent.type(screen.getByRole("textbox", { name: "Component path" }), "server");
    await userEvent.click(within(group).getByRole("button", { name: "Save" }));
    await waitFor(() => expect(writes()).toHaveLength(1));
    expect(writes()[0].components).toEqual([{ name: "server", path: "server" }]);
    await userEvent.click(await within(group).findByRole("button", { name: "Edit" }));
    const path = screen.getByRole("textbox", { name: "Component path" });
    await userEvent.clear(path);
    await userEvent.type(path, "apps/server");
    await userEvent.click(within(group).getByRole("button", { name: "Save" }));
    await waitFor(() => expect(writes()).toHaveLength(2));
    expect(writes()[1].components).toEqual([{ name: "server", path: "apps/server" }]);
    await userEvent.click(await within(group).findByRole("button", { name: "Remove server" }));
    await waitFor(() => expect(writes()).toHaveLength(3));
    expect(writes()[2].components).toEqual([]);
  });

  it("SET-FR-IGPE: a refused component keeps the list and the form, and names the key", async () => {
    handlers.set_factory_settings = () =>
      Promise.reject({ code: "factory_settings_invalid", message: "A component name repeats.", key: "components" });
    renderSection();
    const group = await screen.findByTestId("factory-components-group");
    await userEvent.click(within(group).getByRole("button", { name: "Add component" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Component name" }), "x");
    await userEvent.type(screen.getByRole("textbox", { name: "Component path" }), "x");
    await userEvent.click(within(group).getByRole("button", { name: "Save" }));
    expect(await screen.findByTestId("factory-error-components")).toHaveTextContent("components: A component name repeats.");
    expect(screen.getByTestId("factory-component-form")).toBeInTheDocument();
    expect(within(group).queryByRole("button", { name: "Remove x" })).toBeNull();
  });

  it("SET-FR-YPVJ: four role selects offer Gerald (default) and the agents by nickname; Gerald (default) stores null", async () => {
    stored = settings({ roles: { planning: "a1", floor: null, reconcile: null, architecture: null } });
    renderSection();
    const planning = await screen.findByRole("combobox", { name: "Planning" });
    for (const name of ["Dashboard", "Reconcile", "Architecture"]) {
      expect(screen.getByRole("combobox", { name })).toBeInTheDocument();
    }
    await waitFor(() =>
      expect(within(planning).getAllByRole("option").map((o) => o.textContent)).toEqual(["Gerald (default)", "planner", "foreman"]),
    );
    expect(planning).toHaveValue("a1");
    await userEvent.selectOptions(screen.getByRole("combobox", { name: "Dashboard" }), "a2");
    await waitFor(() => expect(writes()).toHaveLength(1));
    expect(writes()[0].roles.floor).toBe("a2");
    // SET-FR-EUSY: the sentence of the checkbox names the agent of the Dashboard.
    expect(await screen.findByText(/^foreman then watches the runs/)).toBeInTheDocument();
    await userEvent.selectOptions(planning, "");
    await waitFor(() => expect(writes()).toHaveLength(2));
    expect(writes()[1].roles.planning).toBeNull();
  });

  it("SET-FR-YPVJ: a failed list of personal agents still offers the project agents", async () => {
    handlers.list_personal_agents = () => Promise.reject(new Error("down"));
    renderSection();
    const planning = await screen.findByRole("combobox", { name: "Planning" });
    await waitFor(() =>
      expect(within(planning).getAllByRole("option").map((o) => o.textContent)).toEqual(["Gerald (default)", "planner"]),
    );
  });

  it("SET-FR-KEHU, SET-FR-IGPE: the proof checkbox persists at once; a refusal keeps the value and names the key", async () => {
    renderSection();
    const proof = () => screen.getByRole("checkbox", { name: /Proof of delivery/ });
    const box = await screen.findByRole("checkbox", { name: /Proof of delivery/ });
    expect(box).toBeChecked();
    expect(screen.getByText("Each run then makes one page that shows what changed, with pictures of the before and the after.")).toBeInTheDocument();
    await userEvent.click(box);
    await waitFor(() => expect(writes()).toHaveLength(1));
    expect(writes()[0].proofOfDelivery).toBe(false);
    await waitFor(() => expect(proof()).not.toBeChecked());
    handlers.set_factory_settings = () =>
      Promise.reject({ code: "factory_settings_invalid", message: "Not valid.", key: "proofOfDelivery" });
    await userEvent.click(proof());
    expect(await screen.findByTestId("factory-error-proofOfDelivery")).toHaveTextContent("proofOfDelivery: Not valid.");
    expect(proof()).not.toBeChecked();
  });

  it("SET-FR-EUSY, SET-FR-IGPE: the agent works without the author only where the author switches it on", async () => {
    renderSection();
    const box = await screen.findByRole("checkbox", { name: "The agent keeps approved work moving" });
    expect(box).not.toBeChecked();
    expect(screen.getByText(/^Gerald then watches.*restart a turn that is stuck.*Its turns cost tokens\./)).toBeInTheDocument();
    await userEvent.click(box);
    await waitFor(() => expect(writes()).toHaveLength(1));
    expect(writes()[0].maintainerActs).toBe(true);
    await waitFor(() => expect(box).toBeChecked());
  });
});
