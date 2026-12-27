/**
 * The request tab (`RQT-request-tab.md`).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invokeMock(...args) }));
const listeners: Record<string, ((event: { payload: unknown }) => void)[]> = {};
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, handler: (event: { payload: unknown }) => void) => {
    (listeners[name] ??= []).push(handler);
    return () => void (listeners[name] = (listeners[name] ?? []).filter((h) => h !== handler));
  }),
}));
const openUrl = vi.hoisted(() => vi.fn(() => Promise.resolve()));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl }));

import { factoryTabOf } from "../../../hooks/shell/discussionActions";
import { resetLogBufferForTest } from "../../../logging";
import { resetAgentRegistry } from "../../../state/agentRegistry";
import { resetDiscussionColumns } from "../../../state/discussionColumn";
import { factoryGone } from "../../../state/factoryRestore";
import { configureFactoryShell, factoryTabId, resetFactoryTabsForTest, type FactoryShellRoutes } from "../../../state/factoryTabs";
import { factoryState, item } from "../../../test/factoryFixtures";
import type { IntakeRequest, Tab } from "../../../types";
import { FactoryTabView } from "./FactoryTabView";
import { stateTone, stateWords } from "./rqtModel";

let request: IntakeRequest | { refused: string };
let routes: { openTab: ReturnType<typeof vi.fn>; relabel: ReturnType<typeof vi.fn> };

const TARGET = { kind: "request" as const, requestId: "r1" };
const THREAD = {
  id: "rq-1",
  target: { kind: "factory", surface: "intake", subject: "r1" },
  fragmentTarget: null,
  comments: [
    {
      id: "c1",
      author: { kind: "agent", agentId: "external:c1", handle: "claude", title: "External agent" },
      body: "The words of the request",
      quotes: [],
      attachments: [],
      createdAt: "2026-12-27T09:00:00Z",
    },
  ],
  resolved: false,
  createdAt: "2026-12-27T09:00:00Z",
  updatedAt: "2026-12-27T09:00:00Z",
};
const calls = (cmd: string) => invokeMock.mock.calls.filter((c) => c[0] === cmd);
const emit = (name: string) => act(() => (listeners[name] ?? []).forEach((h) => h({ payload: { requestId: "r1" } })));

beforeEach(() => {
  resetLogBufferForTest();
  resetAgentRegistry();
  resetDiscussionColumns();
  resetFactoryTabsForTest();
  openUrl.mockClear();
  request = {
    id: "r1",
    title: "Send one alert",
    text: "An alert comes **two** times.\n\n![a chart](https://example.com/spy.png)",
    links: ["https://example.com/ticket/7", "docs/alerts.md"],
    source: { kind: "external_agent", connectionId: "c1", name: "claude" },
    createdAt: "2026-12-27T09:00:00Z",
    discussionId: "rq-1",
    state: "planned",
    failure: null,
    work: [
      {
        kind: "defect",
        id: "t1",
        title: "Alerts come twice",
        status: "awaiting_merge",
        pullRequest: { url: "https://github.com/acme/widgets/pull/12", state: "open" },
      },
      { kind: "change", id: "d9", title: "Write one log line", status: "no_task", pullRequest: null },
    ],
  };
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) => {
    switch (cmd) {
      case "append_log_records":
        return Promise.resolve();
      case "get_intake_request":
        return "refused" in request
          ? Promise.reject({ code: request.refused, message: "The Factory state could not be read." })
          : Promise.resolve(structuredClone(request));
      case "get_factory_state":
        return Promise.resolve(factoryState({ items: [item("t1", "defect", { status: "awaiting_merge" })] }));
      case "list_discussions":
        return Promise.resolve([structuredClone(THREAD)]);
      case "read_discussion_question_set":
        return Promise.resolve(null);
      case "list_agent_turns":
      case "list_project_agents":
        return Promise.resolve([]);
      default:
        return Promise.reject(new Error(`unexpected ${cmd}`));
    }
  });
  routes = { openTab: vi.fn(), relabel: vi.fn() };
  configureFactoryShell(routes as unknown as FactoryShellRoutes);
});
afterEach(cleanup);

const renderTab = () => render(<FactoryTabView target={TARGET} />);

describe("the request tab", () => {
  it("RQT-FR-GJYX, RQT-FR-IMEU, RQT-FR-ZUXA: it names the sender and the state, takes the title, and reads again on a change", async () => {
    renderTab();
    expect(await screen.findByRole("heading", { name: "Send one alert" })).toBeInTheDocument();
    expect(screen.getByText("From claude")).toBeInTheDocument();
    expect(screen.getByTestId("rqt-state")).toHaveTextContent("Planned");
    expect(routes.relabel).toHaveBeenCalledWith(TARGET, "Send one alert");
    request = { ...(request as IntakeRequest), state: "done" };
    emit("intake-changed");
    await waitFor(() => expect(screen.getByTestId("rqt-state")).toHaveTextContent("Done"));
    expect(factoryTabOf({ kind: "factory", surface: "intake", subject: "r1" }, "rq-1")).toEqual(TARGET);
    expect(factoryTabId(TARGET)).toBe("factory:request:r1");
  });

  it("RQT-FR-KUGF: the text loads no image of another computer, and only an address opens", async () => {
    renderTab();
    await screen.findByText("two");
    expect(document.querySelector("img")).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "https://example.com/ticket/7" }));
    await waitFor(() => expect(openUrl).toHaveBeenCalledWith("https://example.com/ticket/7"));
    expect(screen.queryByRole("button", { name: "docs/alerts.md" })).toBeNull();
    expect(screen.getByText("docs/alerts.md")).toBeInTheDocument();
  });

  it("RQT-FR-LJWZ: each piece of work has its kind, its status, and its pull request, and opens its item", async () => {
    renderTab();
    const work = await screen.findByTestId("rqt-work");
    await waitFor(() => expect(work.children[0]).toHaveTextContent("DefectAlerts come twiceno PRpull request 12, open"));
    expect(work.children[1]).toHaveTextContent("Change requestWrite one log lineno task yet");
    await userEvent.click(within(work).getByRole("button", { name: "Alerts come twice" }));
    expect(routes.openTab).toHaveBeenCalledWith({ kind: "change_request", itemId: "t1" }, "Change request");
    await userEvent.click(within(work).getByRole("button", { name: "pull request 12, open" }));
    await waitFor(() => expect(openUrl).toHaveBeenCalledWith("https://github.com/acme/widgets/pull/12"));
  });

  it("RQT-FR-ZQCA: a request of another computer and a failed read say what happened", async () => {
    request = { refused: "unknown_request" };
    const view = renderTab();
    expect(await screen.findByText("This request does not exist on this computer.")).toBeInTheDocument();
    view.unmount();
    request = { refused: "factory_state_unavailable" };
    renderTab();
    expect(await screen.findByRole("alert")).toBeInTheDocument();
    const before = calls("get_intake_request").length;
    await userEvent.click(screen.getByRole("button", { name: "Try again" }));
    await waitFor(() => expect(calls("get_intake_request").length).toBe(before + 1));
  });

  it("RQT-FR-MLWZ, RQT-FR-RWSB: its thread stands beside it, and the sender shows as an external agent", async () => {
    renderTab();
    const column = await screen.findByTestId("rqt-discussion");
    expect(await within(column).findByText("The words of the request")).toBeInTheDocument();
    expect(calls("list_discussions")[0][1]).toEqual({ target: { kind: "factory", surface: "intake", subject: "r1" } });
    expect(column).toHaveTextContent("claude");
    expect(column).toHaveTextContent("External agent");
  });

  it("TAB-FR-LQME: a restored tab goes only when the request is unknown", async () => {
    const tab = { id: "factory:request:r1", label: "Request", kind: "factory", factory: TARGET } as Tab;
    request = { refused: "factory_state_unavailable" };
    expect([...(await factoryGone([tab]))]).toEqual([]);
    request = { refused: "unknown_request" };
    expect([...(await factoryGone([tab]))]).toEqual([tab.id]);
  });

  it.each([
    ["in_work", null, "Gerald works on it", null],
    ["failed", "slot_agent_unavailable", "Not finished: no agent is available to answer. Choose one in the Factory settings.", "danger"],
    ["failed", "rate_limited", "Not finished: Gerald could not answer. The discussion says why.", "danger"],
    ["needs_answers", null, "Has questions", "accent"],
    ["waits_for_go", null, "Waits for your Go", "accent"],
    ["declined", null, "Declined", null],
    ["answered", null, "Answered", null],
  ] as const)("RQT-FR-ZUXA: the words of %s with %s", (state, failure, words, tone) => {
    expect(stateWords({ state, failure }, "Gerald")).toBe(words);
    expect(stateTone(state)).toBe(tone);
  });
});
