/**
 * The pages of the discussion chooser (`../../specifications/ui/CMT-comments.md`
 * CMT-FR-DOWZ). jsdom lays nothing out, so each test gives the row, the tabs
 * and the fixed controls their widths.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, within } from "@testing-library/react";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => {}),
}));

import { resetLogBufferForTest } from "../logging";
import { resetDraftDiscussions } from "../state/draftDiscussion";
import { CONTEXT_ESTIMATE, otherCommand } from "../test/invokeMocks";
import { resetLayoutPreferencesCache } from "../state/layoutPreferences";
import { columnElement, discussionSaying as thread, type ColumnProps } from "../test/draftDiscussionFixtures";
import { pageOf, pageStarts } from "./DraftDiscussion/useChooserPages";

const TAB_PX = 40;
const wide = new Set<string>();
const FIXED_PX = 30;
const PAGER_PX = 80;
let rowPx = 300;
const observers = new Set<() => void>();
const resizeAll = () => observers.forEach((callback) => callback());

function widthOf(el: HTMLElement): number {
  if (el.hasAttribute("data-chooser-pager")) return PAGER_PX;
  if (el.hasAttribute("data-chooser-fixed")) return FIXED_PX;
  if (el.dataset.discussionId) return wide.has(el.dataset.discussionId) ? 2 * TAB_PX : TAB_PX;
  return 0;
}

class FakeResizeObserver {
  constructor(private readonly callback: () => void) {
    observers.add(callback);
  }
  observe() {}
  unobserve() {}
  disconnect() {
    observers.delete(this.callback);
  }
}

const discussions = Array.from({ length: 10 }, (_, at) => thread(`disc-${at + 1}`, [`message ${at + 1}`]));

beforeEach(() => {
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) => {
    if (cmd === "estimate_discussion_context") return Promise.resolve(CONTEXT_ESTIMATE);
    if (cmd === "list_agent_turns") return Promise.resolve([]);
    return otherCommand(cmd);
  });
  resetLogBufferForTest();
  resetDraftDiscussions();
  resetLayoutPreferencesCache();
  rowPx = 300;
  wide.clear();
  observers.clear();
  vi.spyOn(HTMLElement.prototype, "offsetWidth", "get").mockImplementation(function (this: HTMLElement) {
    return widthOf(this);
  });
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockImplementation(function (this: HTMLElement) {
    return this.classList.contains("dds-discussion__threads") ? rowPx : 0;
  });
  vi.stubGlobal("ResizeObserver", FakeResizeObserver);
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

function column(over: Partial<ColumnProps> = {}) {
  return columnElement({ discussions, selectedThreadId: "disc-1", ...over });
}

const tabNames = () => screen.getAllByRole("tab").map((t) => t.textContent?.trim());

describe("the pages of the discussion chooser (CMT-FR-DOWZ)", () => {
  it("CMT-FR-DOWZ: tabs that do not fit go to pages, and the controls stay", async () => {
    render(column());
    await screen.findByTestId("comment-thread-disc-1");
    // 300 px less the new-discussion control leaves 270 px: six tabs do not
    // fit all ten, and with the pager four fit.
    expect(tabNames()).toEqual(["1", "2", "3", "4"]);
    expect(screen.getByTestId("discussion-page")).toHaveTextContent("1/3");
    expect(screen.getByRole("button", { name: "Earlier discussions" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Later discussions" })).toBeEnabled();
    expect(screen.getByTestId("discussion-new")).toBeInTheDocument();
  });

  it("CMT-FR-DOWZ: where every tab fits there is one page and no pager", async () => {
    rowPx = 1000;
    render(column());
    await screen.findByTestId("comment-thread-disc-1");
    expect(tabNames()).toHaveLength(10);
    expect(screen.queryByTestId("discussion-pager")).toBeNull();
  });

  it("CMT-FR-DOWZ: the page that shows holds the selected discussion, and a tab keeps its number", async () => {
    render(column({ selectedThreadId: "disc-6" }));
    await screen.findByTestId("comment-thread-disc-6");
    expect(tabNames()).toEqual(["5", "6", "7", "8"]);
    expect(screen.getByTestId("discussion-page")).toHaveTextContent("2/3");
    const selected = screen.getByRole("tab", { selected: true });
    expect(selected).toHaveTextContent("6");
    expect(selected).toHaveAttribute("title", "Discussion 6");
  });

  it("CMT-FR-DOWZ: the next and previous controls select the discussion beside the page", async () => {
    const onSelectThread = vi.fn();
    const view = render(column({ onSelectThread }));
    await screen.findByTestId("comment-thread-disc-1");
    act(() => screen.getByRole("button", { name: "Later discussions" }).click());
    expect(onSelectThread).toHaveBeenLastCalledWith("disc-5");
    act(() => view.rerender(column({ onSelectThread, selectedThreadId: "disc-9" })));
    expect(tabNames()).toEqual(["9", "10"]);
    expect(screen.getByTestId("discussion-page")).toHaveTextContent("3/3");
    expect(screen.getByRole("button", { name: "Later discussions" })).toBeDisabled();
    act(() => screen.getByRole("button", { name: "Earlier discussions" }).click());
    expect(onSelectThread).toHaveBeenLastCalledWith("disc-8");
  });

  it("CMT-FR-DOWZ: the resolved disclosure stays, and expanding it adds its discussions to the pages", async () => {
    const withResolved = discussions.map((d, at) => (at >= 6 ? { ...d, resolved: true } : d));
    render(column({ discussions: withResolved }));
    await screen.findByTestId("comment-thread-disc-1");
    // 300 px less two fixed controls leaves 240 px: six open tabs fit.
    expect(tabNames()).toEqual(["1", "2", "3", "4", "5", "6"]);
    expect(screen.queryByTestId("discussion-pager")).toBeNull();
    const disclosure = screen.getByRole("button", { name: "4 resolved" });
    act(() => disclosure.click());
    // Ten tabs do not fit in 240 px: with the pager, four fit.
    expect(tabNames()).toEqual(["1", "2", "3", "4"]);
    expect(screen.getByTestId("discussion-page")).toHaveTextContent("1/3");
    expect(screen.getByRole("button", { name: "4 resolved" })).toBeInTheDocument();
  });

  it("CMT-FR-DOWZ: a narrower column shows fewer tabs on each page", async () => {
    rowPx = 1000;
    const view = render(column({ selectedThreadId: "disc-10" }));
    await screen.findByTestId("comment-thread-disc-10");
    expect(tabNames()).toHaveLength(10);
    rowPx = 230;
    act(() => resizeAll());
    // 200 px less the pager leaves room for three tabs: 10 is alone on page 4.
    expect(tabNames()).toEqual(["10"]);
    expect(screen.getByTestId("discussion-page")).toHaveTextContent("4/4");
    const pager = screen.getByTestId("discussion-pager");
    expect(within(pager).getByRole("button", { name: "Later discussions" })).toBeDisabled();
    act(() => view.rerender(column({ selectedThreadId: "disc-8" })));
    expect(tabNames()).toEqual(["7", "8", "9"]);
  });

  it("CMT-FR-DOWZ: while the composer of another discussion stands, the page stays", async () => {
    render(column({ selectedThreadId: "disc-6" }));
    await screen.findByTestId("comment-thread-disc-6");
    act(() => screen.getByTestId("discussion-new").click());
    expect(await screen.findByTestId("draft-open-discussion")).toBeInTheDocument();
    expect(tabNames()).toEqual(["5", "6", "7", "8"]);
  });
});

describe("the pages of a chooser that changes (CMT-FR-DOWZ)", () => {
  it("CMT-FR-DOWZ: each page holds as many tabs of their own widths as fit", async () => {
    wide.add("disc-2");
    wide.add("disc-10");
    render(column({ selectedThreadId: "disc-10" }));
    await screen.findByTestId("comment-thread-disc-10");
    // 190 px beside the pager: 1, 2 (80 px) and 3 fill page 1 at 160 px.
    expect(tabNames()).toEqual(["8", "9", "10"]);
    expect(screen.getByTestId("discussion-page")).toHaveTextContent("3/3");
    expect(screen.getByRole("tab", { selected: true })).toHaveTextContent("10");
  });

  it("CMT-FR-DOWZ: where one tab and the controls do not fit, the row lets the tab give up width", async () => {
    rowPx = 100;
    const view = render(column({ selectedThreadId: "disc-3" }));
    await screen.findByTestId("comment-thread-disc-3");
    expect(tabNames()).toEqual(["3"]);
    expect(screen.getByRole("tablist")).toHaveAttribute("data-cramped", "true");
    rowPx = 1000;
    act(() => resizeAll());
    expect(tabNames()).toHaveLength(10);
    expect(screen.getByRole("tablist")).not.toHaveAttribute("data-cramped");
    view.unmount();
  });

  it("CMT-FR-DOWZ: a list that gets shorter while a later page shows goes back to a page that exists", async () => {
    const view = render(column({ selectedThreadId: "disc-9" }));
    await screen.findByTestId("comment-thread-disc-9");
    act(() => screen.getByTestId("discussion-new").click());
    expect(await screen.findByTestId("draft-open-discussion")).toBeInTheDocument();
    expect(tabNames()).toEqual(["9", "10"]);
    act(() => view.rerender(column({ selectedThreadId: "disc-9", discussions: discussions.slice(0, 4) })));
    expect(tabNames()).toEqual(["1", "2", "3", "4"]);
    expect(screen.queryByTestId("discussion-pager")).toBeNull();
  });
});

describe("the page arithmetic (CMT-FR-DOWZ)", () => {
  const forty = (n: number) => Array.from({ length: n }, () => 40);

  it("CMT-FR-DOWZ: every tab on one page where all fit, else as many as fit beside the pager", () => {
    expect(pageStarts(forty(5), 200, 0, 80)).toEqual([0]);
    expect(pageStarts(forty(6), 200, 0, 80)).toEqual([0, 3]);
    expect(pageStarts(forty(6), 200, 4, 80)).toEqual([0, 2, 4]);
    expect(pageStarts([100, 20, 20, 20], 150, 0, 40)).toEqual([0, 1]);
  });

  it("CMT-FR-DOWZ: a page holds at least one tab, and a row that is not laid out holds every tab", () => {
    expect(pageStarts([40, 40], 50, 0, 80)).toEqual([0, 1]);
    expect(pageStarts(forty(7), 0, 0, 80)).toEqual([0]);
    expect(pageStarts([], 200, 0, 80)).toEqual([0]);
  });

  it("CMT-FR-DOWZ: the page of the selection, else the page kept, inside the pages", () => {
    expect(pageOf([0, 3, 6], 7, 0)).toBe(2);
    expect(pageOf([0, 3, 6], 3, 0)).toBe(1);
    expect(pageOf([0, 3, 6], -1, 1)).toBe(1);
    expect(pageOf([0, 3], -1, 5)).toBe(1);
  });
});
