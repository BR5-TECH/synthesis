/**
 * The plan tags of a draft's action row
 * (`../../specifications/ui/NAW-new-artifact.md` NAW-FR-TXKN, NAW-FR-SGVS,
 * NAW-FR-PHGO).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";

vi.mock("mermaid", async () => (await import("../test/mermaidMock")).mermaidModule);

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => {}),
}));

import { FeatureTag } from "./NewArtifactWorkspace/FeatureTag";
import { PlanTags } from "./NewArtifactWorkspace/PlanTags";
import { resetTabViewsForTest, takeTabView } from "../state/factoryTabRequests";
import { configureFactoryShell, factoryTabId, type FactoryShellRoutes } from "../state/factoryTabs";
import { FLUSH_DELAY_MS, resetLogBufferForTest } from "../logging";
import { clearAllDiscussionSessions } from "../state/discussionSession";
import { resetDraftDiscussions } from "../state/draftDiscussion";
import { resetToasts } from "../state/toasts";
import { makeStubs, renderWorkspace } from "../test/newArtifactFixtures";
import { resetMermaidMock } from "../test/mermaidMock";
import { resetMermaidForTest } from "./markdownMermaidRender";
import type { FlowItemMatch } from "../types";

const MATCHES: FlowItemMatch[] = [
  { flowId: "plans/payments.flow", flowName: "Payments v2", delivery: false, itemId: "t1", itemName: "Tokenize", kind: "task" },
  { flowId: "plans/unnamed.flow", flowName: "", delivery: false, itemId: "x1", itemName: "Decline text", kind: "defect" },
];

function answer(items: FlowItemMatch[] | Error | Promise<FlowItemMatch[]>) {
  invokeMock.mockImplementation((cmd: string) => {
    if (cmd === "append_log_records") return Promise.resolve();
    if (cmd === "find_flow_items_for_draft") {
      return items instanceof Error ? Promise.reject(items) : Promise.resolve(items);
    }
    return Promise.reject(new Error(`unexpected command ${cmd}`));
  });
}

/** The records of every log flush, as one text. */
const loggedText = () =>
  JSON.stringify(invokeMock.mock.calls.filter(([cmd]) => cmd === "append_log_records"));

beforeEach(() => {
  invokeMock.mockReset();
  resetLogBufferForTest();
  resetToasts();
  clearAllDiscussionSessions();
  resetDraftDiscussions();
  resetMermaidForTest();
  resetMermaidMock();
});
afterEach(() => {
  vi.useRealTimers();
  cleanup();
});

describe("FeatureTag", () => {
  const state = (unpublished: unknown[]) => ({ unpublished, items: [], order: [], queueProposals: [] });
  const waiting = (featureId: string, draftId: string) => ({ featureId, draftId, after: [], itemId: null });
  const wire = (unpublished: unknown[]) =>
    invokeMock.mockImplementation((cmd: string) => {
      switch (cmd) {
        case "append_log_records":
          return Promise.resolve();
        case "get_factory_state":
          return Promise.resolve(state(unpublished));
        case "get_delivery_source":
          return Promise.resolve({ kind: "file", flowId: "p.flow", path: "p.flow" });
        case "load_artifact_contents_by_id":
          return Promise.resolve({
            body: JSON.stringify({ version: 3, name: "P", items: [{ id: "f1", kind: "feature", name: "Agent profiles" }], edges: [] }),
            checksum: "c",
          });
        default:
          return Promise.reject(new Error(`unexpected command ${cmd}`));
      }
    });
  afterEach(() => {
    configureFactoryShell(null);
    resetTabViewsForTest();
  });

  it("NAW-FR-CQDF: a change request with no task names its feature and its place, and opens the change request tab on it", async () => {
    wire([waiting("f1", "d1"), waiting("f2", "d3"), waiting("f1", "d2")]);
    const openTab = vi.fn();
    configureFactoryShell({ openTab } as unknown as FactoryShellRoutes);
    render(<FeatureTag draftId="d2" />);
    const tag = await screen.findByTestId("draft-feature-tag");
    await waitFor(() => expect(tag).toHaveTextContent("Change request of Agent profiles · 2 of 2"));
    fireEvent.click(tag);
    const target = { kind: "change_request", itemId: "f1" } as const;
    expect(openTab).toHaveBeenCalledWith(target, "Change request");
    expect(takeTabView(factoryTabId(target))).toBe("draft:d2");
  });

  it("NAW-FR-CQDF: a draft that belongs to no feature shows no tag and reads no plan", async () => {
    wire([waiting("f2", "d3")]);
    render(<FeatureTag draftId="d2" />);
    await waitFor(() => expect(invokeMock).toHaveBeenCalledWith("get_factory_state"));
    await act(async () => {});
    expect(screen.queryByTestId("draft-feature-tag")).toBeNull();
    expect(invokeMock).not.toHaveBeenCalledWith("get_delivery_source");
  });
});

describe("PlanTags", () => {
  it("NAW-FR-TXKN: one tag per plan item names the Flow and the item with its kind glyph", async () => {
    answer(MATCHES);
    render(<PlanTags draftId="d1" />);
    const tags = await screen.findAllByTestId("draft-plan-tag");
    expect(tags).toHaveLength(2);
    expect(tags[0]).toHaveTextContent("☐ Payments v2 › Tokenize");
    expect(tags[0]).toHaveAccessibleName("Open Task Tokenize in the plan Payments v2");
    // A Flow with no name is named by its file.
    expect(tags[1]).toHaveTextContent("✱ unnamed.flow › Decline text");
    expect(invokeMock).toHaveBeenCalledWith("find_flow_items_for_draft", { draftId: "d1" });
  });

  it("NAW-FR-TXKN: activating a tag opens that Flow through the open route", async () => {
    answer(MATCHES);
    const open = vi.fn();
    render(<PlanTags draftId="d1" onOpenArtifact={open} />);
    fireEvent.click((await screen.findAllByTestId("draft-plan-tag"))[0]);
    expect(open).toHaveBeenCalledWith({
      id: "plans/payments.flow",
      name: "payments.flow",
      artifactType: "flow",
    });
  });

  it("NAW-FR-PHGO: a tag of an item of the delivery shows that item on the Map tab and opens no Flow", async () => {
    answer([{ ...MATCHES[0], delivery: true }]);
    const open = vi.fn();
    const show = vi.fn();
    render(<PlanTags draftId="d1" onOpenArtifact={open} onShowDeliveryItem={show} />);
    fireEvent.click(await screen.findByTestId("draft-plan-tag"));
    expect(show).toHaveBeenCalledWith("t1");
    expect(open).not.toHaveBeenCalled();
  });

  it("NAW-FR-PHGO: a tag of a GitHub plan, which has no Flow file, shows the item on the Map tab and is named by the Project title", async () => {
    answer([{ flowId: null, flowName: "Payments board", delivery: true, itemId: "i42", itemName: "Card form", kind: "task" }]);
    const open = vi.fn();
    const show = vi.fn();
    render(<PlanTags draftId="d1" onOpenArtifact={open} onShowDeliveryItem={show} />);
    const tag = await screen.findByTestId("draft-plan-tag");
    expect(tag).toHaveTextContent("Payments board › Card form");
    fireEvent.click(tag);
    expect(show).toHaveBeenCalledWith("i42");
    expect(open).not.toHaveBeenCalled();
  });

  it("NAW-FR-TXKN: the items are read again for each mount, so a tab made active again reads them anew", async () => {
    answer(MATCHES);
    const first = render(<PlanTags draftId="d1" />);
    await screen.findAllByTestId("draft-plan-tag");
    first.unmount();
    answer([MATCHES[0]]);
    render(<PlanTags draftId="d1" />);
    await waitFor(() => expect(screen.getAllByTestId("draft-plan-tag")).toHaveLength(1));
    expect(
      invokeMock.mock.calls.filter(([cmd]) => cmd === "find_flow_items_for_draft"),
    ).toHaveLength(2);
  });

  it("NAW-FR-SGVS: a draft that belongs to no plan item carries no tag and no placeholder", async () => {
    let settle!: (items: FlowItemMatch[]) => void;
    const read = new Promise<FlowItemMatch[]>((res) => (settle = res));
    answer(read);
    const { container } = render(<PlanTags draftId="d1" />);
    expect(invokeMock).toHaveBeenCalledWith("find_flow_items_for_draft", { draftId: "d1" });
    // The answer lands before the assertion, so an empty row is the answer's.
    await act(async () => {
      settle([]);
      await read;
    });
    expect(screen.queryByTestId("draft-plan-tag")).toBeNull();
    expect(container).toBeEmptyDOMElement();
  });

  it("NAW-FR-SGVS: a failed read shows no tag and is logged by its code", async () => {
    vi.useFakeTimers();
    answer(Object.assign(new Error("the project at /home/me is gone"), { code: "no_project_open" }));
    const { container } = render(<PlanTags draftId="d1" />);
    await act(async () => {
      await vi.advanceTimersByTimeAsync(FLUSH_DELAY_MS);
    });
    expect(container).toBeEmptyDOMElement();
    expect(loggedText()).toContain("plan items of a draft could not be read");
    expect(loggedText()).toContain("no_project_open");
    expect(loggedText()).not.toContain("/home/me");
  });
});

describe("the plan tags in the New Artifact tab (NAW-FR-TXKN)", () => {
  const { stub } = makeStubs(invokeMock);

  it("NAW-FR-TXKN: the tab's action row carries the tag, and activating it calls the shell's open route with the Flow", async () => {
    stub();
    const base = invokeMock.getMockImplementation();
    invokeMock.mockImplementation((cmd: string, args: unknown) =>
      cmd === "find_flow_items_for_draft" ? Promise.resolve([MATCHES[0]]) : base?.(cmd, args),
    );
    const onOpenArtifact = vi.fn();
    renderWorkspace(undefined, { onOpenArtifact });

    const row = await screen.findByTestId("draft-workspace-chrome");
    const tag = await within(row).findByTestId("draft-plan-tag");
    expect(tag).toHaveTextContent("Payments v2 › Tokenize");
    fireEvent.click(tag);
    expect(onOpenArtifact).toHaveBeenCalledWith(
      expect.objectContaining({ id: "plans/payments.flow", artifactType: "flow" }),
    );
    expect(invokeMock).toHaveBeenCalledWith("find_flow_items_for_draft", { draftId: "d1" });
  });

  it("NAW-FR-PHGO: a tag of an item of the delivery calls the shell's route to that item, and opens no Flow", async () => {
    stub();
    const base = invokeMock.getMockImplementation();
    invokeMock.mockImplementation((cmd: string, args: unknown) =>
      cmd === "find_flow_items_for_draft" ? Promise.resolve([{ ...MATCHES[0], delivery: true }]) : base?.(cmd, args),
    );
    const onOpenArtifact = vi.fn();
    const onShowDeliveryItem = vi.fn();
    renderWorkspace(undefined, { onOpenArtifact, onShowDeliveryItem });

    const row = await screen.findByTestId("draft-workspace-chrome");
    fireEvent.click(await within(row).findByTestId("draft-plan-tag"));
    expect(onShowDeliveryItem).toHaveBeenCalledWith("t1");
    expect(onOpenArtifact).not.toHaveBeenCalled();
  });
});
