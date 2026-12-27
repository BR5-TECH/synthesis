/**
 * The Dashboard conversation outside the Dashboard: the control of the agent
 * with its small window (`GPR-gerald-presence.md`), and the **Project** view of
 * a document tab (`DDS-draft-discussion.md` DDS-FR-BYRP to DDS-FR-XAKA).
 */
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invokeMock(...args) }));
const listeners = vi.hoisted(() => ({}) as Record<string, ((event: { payload: unknown }) => void)[]>);
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, handler: (event: { payload: unknown }) => void) => {
    (listeners[name] ??= []).push(handler);
    return () => void (listeners[name] = (listeners[name] ?? []).filter((h) => h !== handler));
  }),
}));

vi.mock("mermaid", async () => (await import("../../test/mermaidMock")).mermaidModule);

import { takeDashboardRequest } from "../../state/dashboardRequests";
import { EditSessionStore } from "../../state/editSessions";
import { editorViewOf, requestProjectView, setEditorView } from "../../state/editorViews";
import { getDiscussionSession } from "../../state/discussionSession";
import { dashboardBackend, said, THREAD_ID, type DashboardBackend } from "../../test/dashboardFixtures";
import { inboxItem } from "../../test/factoryFixtures";
import type { AgentTurn, Discussion, Tab } from "../../types";
import { resetMermaidMock } from "../../test/mermaidMock";
import { DiagramSourceHost } from "../DiagramEditor";
import { resetDiagramEditorForTest, setDiagramEditorOpening } from "../DiagramEditor/store";
import { resetMermaidForTest } from "../markdownMermaidRender";
import { AgentPresence, presenceWords } from "./AgentPresence";
import { ColumnViews } from "./ProjectView";
import { subjectOfTab } from "./tabSubject";

const HLD = "docs/HLD.md";
const HOME: Tab = { id: "dashboard", label: "Dashboard" };
const FEATURE: Tab = { id: "factory:f1", label: "Card capture", kind: "factory", factory: { kind: "plan_feature", itemId: "f1" } };
const FILE: Tab = { id: `art:${HLD}`, label: "HLD.md", kind: "editor", artifactId: HLD };

let backend: DashboardBackend;
const onGoHome = vi.fn();
const onOverlayOpening = vi.fn();

beforeEach(() => {
  backend = dashboardBackend(invokeMock, listeners);
  backend.comments = [said("me", "What is next?", 5), said("gerald", "Card form is next.", 4)];
  onGoHome.mockClear();
  onOverlayOpening.mockClear();
  resetMermaidForTest();
  resetMermaidMock();
  resetDiagramEditorForTest();
});
afterEach(cleanup);

function Host({ tab }: { tab: Tab }) {
  const [open, setOpen] = useState(false);
  return (
    <AgentPresence tab={tab} sessions={new EditSessionStore()} open={open} onOpenChange={setOpen} onOverlayOpening={onOverlayOpening} onGoHome={onGoHome} />
  );
}
const control = () => screen.getByTestId("agent-presence");
const turn = (surface: string, state: string): AgentTurn =>
  ({ id: "turn-1", agentId: "g", nickname: "Gerald", state, origin: { discussionId: "x", target: { kind: "factory", surface, subject: null } } }) as unknown as AgentTurn;

describe("the control", () => {
  it("GPR-FR-PJDT, GPR-FR-NOBA, GPR-FR-KTBU, GPR-FR-OOMZ: its state follows the turns of the conversation and the inbox", async () => {
    render(<Host tab={HOME} />);
    await waitFor(() => expect(control()).toHaveAccessibleName("Gerald"));
    backend.emit("agent-turn-state-changed", turn("run", "running"));
    expect(control()).toHaveAttribute("data-state", "quiet");
    backend.emit("agent-turn-state-changed", turn("floor", "running"));
    expect(control()).toHaveAttribute("data-state", "works");
    backend.inbox = [inboxItem("i1", "merge")];
    backend.emit("factory-inbox-changed");
    await waitFor(() => expect(control()).toHaveAccessibleName("Gerald, works, 1 waits for you"));
    expect(presenceWords("Gerald", false, 120)).toBe("Gerald, 120 wait for you");
  });

  it("GPR-FR-NVWM: a dot shows a message that no window with the focus showed", async () => {
    const focus = vi.spyOn(document, "hasFocus").mockReturnValue(false);
    backend.layout = { factoryView: { conversationRead: backend.comments[1].createdAt } };
    render(<AgentPresence projectKey="/dot" tab={HOME} sessions={new EditSessionStore()} open={false} onOpenChange={vi.fn()} onOverlayOpening={onOverlayOpening} onGoHome={onGoHome} />);
    await waitFor(() => expect(backend.calls("load_layout_preferences")).not.toHaveLength(0));
    await waitFor(() => expect(control()).toHaveAccessibleName("Gerald"));
    backend.comments = [...backend.comments, said("gerald", "The run stopped.", 0)];
    backend.emit("discussion-changed", backend.thread());
    expect(await screen.findByTestId("agent-presence-new")).toBeInTheDocument();
    expect(control()).toHaveAccessibleName("Gerald, new message");
    focus.mockRestore();
  });

  it("GPR-FR-EQEN, GPR-FR-WEHX: on the Dashboard it asks the page, and in a document it shows the Project view", async () => {
    backend.inbox = [inboxItem("i1", "merge")];
    const { rerender } = render(<Host tab={HOME} />);
    await waitFor(() => expect(control()).toHaveAttribute("data-state", "needs"));
    await userEvent.click(control());
    expect(takeDashboardRequest()).toEqual({ kind: "waits" });
    rerender(<Host tab={FILE} />);
    await userEvent.click(control());
    expect(editorViewOf(HLD)).toBe("project");
    expect(screen.queryByRole("dialog")).toBeNull();
  });
});

describe("the small window", () => {
  it("GPR-FR-IADA, GPR-FR-AAVO: it shows the conversation, and the next message is about the tab", async () => {
    render(<Host tab={FEATURE} />);
    await userEvent.click(control());
    expect(onOverlayOpening).toHaveBeenCalledOnce();
    const dialog = await screen.findByRole("dialog", { name: "Gerald" });
    expect(await within(dialog).findByText("Card form is next.")).toBeInTheDocument();
    expect(within(dialog).queryByTestId("rest")).toBeNull();
    expect(within(dialog).getByText("Card capture")).toBeInTheDocument();
    await userEvent.type(within(dialog).getByPlaceholderText("Message Gerald"), "Is this ready?");
    await userEvent.click(within(dialog).getByRole("button", { name: /^(Send|Post|Reply)/ }));
    await waitFor(() => expect(backend.calls("add_comment")).toMatchObject([{ discussionId: THREAD_ID, body: "Is this ready?", selection: { featureId: "f1" } }]));
  });

  it("GPR-FR-GEPV: Escape closes it with the unsent text kept, and Open the Dashboard goes there", async () => {
    render(<Host tab={FEATURE} />);
    await userEvent.click(control());
    await userEvent.type(await screen.findByPlaceholderText("Message Gerald"), "Not sent");
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(control()).toHaveFocus();
    expect(getDiscussionSession(THREAD_ID).body).toBe("Not sent");
    await userEvent.click(control());
    await userEvent.click(await screen.findByRole("button", { name: "Open the Dashboard" }));
    expect(onGoHome).toHaveBeenCalledOnce();
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("GPR-FR-ILUL, EDT-FR-VKHL: the viewer of a diagram takes the place of the window, which opens again after it", async () => {
    backend.comments = [said("gerald", "The flow:\n\n```mermaid\nflowchart TD\n  A --> B\n```", 4)];
    // The shell closes its floating overlays when a diagram overlay opens.
    setDiagramEditorOpening(() => fireEvent.mouseDown(document));
    render(
      <>
        <Host tab={FEATURE} />
        <DiagramSourceHost />
      </>,
    );
    await userEvent.click(control());
    await userEvent.click(await screen.findByRole("button", { name: "View diagram" }));
    expect(screen.queryByRole("dialog", { name: "Gerald" })).toBeNull();
    expect(screen.getByRole("dialog", { name: "View Mermaid diagram" })).toBeInTheDocument();

    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("dialog", { name: "View Mermaid diagram" })).toBeNull();
    const again = await screen.findByRole("dialog", { name: "Gerald" });
    await waitFor(() => expect(within(again).getByRole("textbox")).toHaveFocus());
  });

  it("GPR-FR-AAVO: the subject of each kind of tab", () => {
    expect(subjectOfTab(FEATURE)).toEqual({ label: "Card capture", selection: { featureId: "f1" } });
    expect(subjectOfTab({ id: "d", label: "Card form", kind: "draft", draftId: "d1" })?.quote?.from).toBe("About the draft Card form");
    expect(subjectOfTab({ id: "s", label: "Search", kind: "search" })).toBeNull();
  });
});

describe("the two views of a document tab", () => {
  const show = () =>
    render(
      <ColumnViews path={HLD} sessions={new EditSessionStore()} hidden={false} open={2}>
        {(shown) => <div data-testid="threads" hidden={!shown} />}
      </ColumnViews>,
    );
  const tab = (name: RegExp) => screen.getByRole("tab", { name });

  it("DDS-FR-BYRP, DDS-FR-OUBJ, DDS-FR-DKNF, DDS-FR-PXOM: a document from the conversation shows the conversation, about the file", async () => {
    requestProjectView(HLD);
    show();
    expect(tab(/^Project/)).toHaveAttribute("aria-selected", "true");
    expect(await screen.findByText("Card form is next.")).toBeInTheDocument();
    expect(screen.getByText("HLD.md")).toBeInTheDocument();
    expect(screen.getByTestId("threads")).not.toBeVisible();
    await userEvent.click(tab(/^This document 2/));
    expect(screen.getByTestId("threads")).toBeVisible();
    expect(screen.queryByText("Card form is next.")).toBeNull();
  });

  it("DDS-FR-XAKA: a new answer in the view that is not shown puts a dot on its name, until the author looks", async () => {
    setEditorView(HLD, "document");
    show();
    await waitFor(() => expect(listeners["discussion-changed"]?.length).toBeGreaterThan(0));
    const other = { ...backend.thread(), id: "d2", target: { kind: "artifact", artifactId: "docs/OTHER.md" }, comments: [said("gerald", "There.", 1)] } as Discussion;
    backend.emit("discussion-changed", other);
    expect(screen.queryByRole("img", { name: "new message" })).toBeNull();
    backend.emit("discussion-changed", backend.thread());
    expect(within(tab(/^Project/)).getByRole("img", { name: "new message" })).toBeInTheDocument();
    await userEvent.click(tab(/^Project/));
    act(() => setEditorView(HLD, "document"));
    expect(screen.queryByRole("img", { name: "new message" })).toBeNull();
  });
});
