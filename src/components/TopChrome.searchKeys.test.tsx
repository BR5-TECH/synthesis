import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { resetAppPreferencesCache } from "../state/appPreferences";
import {
  readConversationSearch,
  resetDashboardRequestsForTest,
  takeDashboardRequest,
} from "../state/dashboardRequests";
import { createEventBus, emitResults, hit, resetHitOrdinals } from "../test/searchEvents";
import {
  Harness,
  overlayMarker,
  searchInput,
  streamResults as streamInto,
  topChromeInvoke,
} from "../test/topChromeHarness";
import type { SearchHit } from "../types";

// The keyboard of the search bar: where the focus goes when the overlay opens
// (SCH-FR-PGIB), the arrow keys between the results (SCH-FR-MWBM), the key
// hint (SNV-FR-OBPP), and keys of an IME composition (SNV-FR-PZJJ). The
// harness and the stubs are those of `TopChrome.test.tsx`.
type User = ReturnType<typeof userEvent.setup>;
const bus = createEventBus();
let searchIds: string[] = [];
const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: (name: string, handler: (ev: { payload: unknown }) => void) =>
    bus.listen(name, handler),
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: async () => null }));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    setResizable: async () => {},
    setMaximizable: async () => {},
    setSize: async () => {},
    isMaximized: async () => false,
    unmaximize: async () => {},
  }),
  LogicalSize: class {
    constructor(
      public width: number,
      public height: number,
    ) {}
  },
}));

const streamResults = (
  user: ReturnType<typeof userEvent.setup>,
  query: string,
  hits: SearchHit[],
) => streamInto(bus, searchIds, user, query, hits);

beforeEach(() => {
  bus.reset();
  searchIds = [];
  resetHitOrdinals();
  resetAppPreferencesCache();
  invokeMock.mockReset();
  invokeMock.mockImplementation(topChromeInvoke(searchIds));
});
afterEach(cleanup);

/** Two Documents results, then one Files result, in the order shown. */
function threeHits(): SearchHit[] {
  return [
    hit({ id: "doc-a", path: "docs/alpha.md", group: "document" }),
    hit({ id: "doc-b", path: "docs/beta.md", group: "document" }),
    hit({ id: "file-c", path: "src/gamma.rs", group: "file" }),
  ];
}

const result = (name: string) => screen.getByText(name).closest(".search-result") as HTMLElement;

describe("the focus when the overlay opens (SCH-FR-PGIB)", () => {
  it("SCH-FR-PGIB: a click on the box outside the input opens the overlay with the focus in the input", async () => {
    const user = userEvent.setup();
    render(<Harness />);
    screen.getByRole("button", { name: "outside-area" }).focus();
    const box = searchInput().closest(".search-input") as HTMLElement;

    await user.click(box);

    expect(overlayMarker()).toBeInTheDocument();
    expect(searchInput()).toHaveFocus();
    await user.keyboard("abc");
    expect(searchInput()).toHaveValue("abc");
  });

  it("SCH-FR-PGIB: a click on the box gives the focus back to the input while the overlay is open", async () => {
    const user = userEvent.setup();
    render(<Harness />);
    await streamResults(user, "a", threeHits());
    result("alpha.md").focus();

    await user.click(searchInput().closest(".search-input") as HTMLElement);

    expect(overlayMarker()).toBeInTheDocument();
    expect(searchInput()).toHaveFocus();
  });
});

describe("the arrow keys between the results (SCH-FR-MWBM)", () => {
  it("SCH-FR-MWBM: Down from the input reaches the first result, and Down and Up move in the order shown, past group headers", async () => {
    const user = userEvent.setup();
    render(<Harness />);
    await streamResults(user, "a", threeHits());

    await user.keyboard("{ArrowDown}");
    expect(result("alpha.md")).toHaveFocus();
    await user.keyboard("{ArrowDown}");
    expect(result("beta.md")).toHaveFocus();
    // The Files header stands between beta.md and gamma.rs.
    await user.keyboard("{ArrowDown}");
    expect(result("gamma.rs")).toHaveFocus();
    // Down on the last result keeps the focus there.
    await user.keyboard("{ArrowDown}");
    expect(result("gamma.rs")).toHaveFocus();
    await user.keyboard("{ArrowUp}");
    expect(result("beta.md")).toHaveFocus();
    await user.keyboard("{ArrowUp}");
    expect(result("alpha.md")).toHaveFocus();
    // SCH-FR-07: moving the focus inside the overlay keeps it open.
    expect(overlayMarker()).toBeInTheDocument();
  });

  it("SCH-FR-MWBM: Up on the first result gives the focus back to the input", async () => {
    const user = userEvent.setup();
    render(<Harness />);
    await streamResults(user, "a", threeHits());
    await user.keyboard("{ArrowDown}");
    expect(result("alpha.md")).toHaveFocus();

    await user.keyboard("{ArrowUp}");
    expect(searchInput()).toHaveFocus();
    expect(overlayMarker()).toBeInTheDocument();
  });

  it("SCH-FR-MWBM, SCH-FR-05: the results of a collapsed group are passed", async () => {
    const user = userEvent.setup();
    render(<Harness />);
    await streamResults(user, "a", threeHits());
    const overlay = document.querySelector(".search-overlay") as HTMLElement;
    await user.click(within(overlay).getByRole("button", { name: "Documents" }));
    expect(screen.queryByText("alpha.md")).toBeNull();

    searchInput().focus();
    await user.keyboard("{ArrowDown}");
    expect(result("gamma.rs")).toHaveFocus();
  });

  it("SCH-FR-MWBM, SCH-FR-09, SCH-FR-07: Enter on a focused result opens it and dismisses the overlay", async () => {
    const onActivateSearchHit = vi.fn();
    const onOpenSearchResults = vi.fn();
    const user = userEvent.setup();
    render(<Harness onActivateSearchHit={onActivateSearchHit} onOpenSearchResults={onOpenSearchResults} />);
    await streamResults(user, "a", threeHits());
    await user.keyboard("{ArrowDown}{ArrowDown}");

    await user.keyboard("{Enter}");

    expect(onActivateSearchHit).toHaveBeenCalledTimes(1);
    expect(onActivateSearchHit.mock.calls[0][0]).toMatchObject({ id: "doc-b" });
    expect(onOpenSearchResults).not.toHaveBeenCalled();
    await waitFor(() => expect(overlayMarker()).not.toBeInTheDocument());
  });

  it("SCH-FR-MWBM, SCH-FR-08: Enter in the input still opens the full results", async () => {
    const onActivateSearchHit = vi.fn();
    const onOpenSearchResults = vi.fn();
    const user = userEvent.setup();
    render(<Harness onActivateSearchHit={onActivateSearchHit} onOpenSearchResults={onOpenSearchResults} />);
    await streamResults(user, "a", threeHits());

    await user.keyboard("{Enter}");

    expect(onOpenSearchResults).toHaveBeenCalledTimes(1);
    expect(onActivateSearchHit).not.toHaveBeenCalled();
  });

  it("SCH-FR-MWBM: Down with no result shown keeps the focus in the input", async () => {
    const user = userEvent.setup();
    render(<Harness />);
    await streamResults(user, "nothing", []);

    await user.keyboard("{ArrowDown}");
    expect(searchInput()).toHaveFocus();
  });
});

describe("the conversation in the search (SCH-FR-WAPP, SCH-FR-XNFR, SCH-FR-JBWZ)", () => {
  beforeEach(resetDashboardRequestsForTest);
  const message = () =>
    hit({
      id: "m1",
      name: "message",
      group: "conversation",
      commentId: "c1",
      author: "Gerald",
      topic: "Refunds",
      at: "2020-03-04T12:00:00Z",
      line: undefined,
      snippet: "a shop can refund in parts",
    });

  it("SCH-FR-WAPP, SCH-FR-JBWZ, TLN-FR-QTYX: a message shows its facts, and the query stays after it opened", async () => {
    const onActivateSearchHit = vi.fn();
    const user = userEvent.setup();
    render(<Harness onActivateSearchHit={onActivateSearchHit} />);
    await user.type(searchInput(), "refund");
    await waitFor(() => expect(searchIds).toHaveLength(1));
    act(() => emitResults(bus, searchIds[0], [message()]));

    const row = (await screen.findByText("Refunds")).closest(".search-result-entry") as HTMLElement;
    expect(row).toHaveTextContent(/2020.*Gerald.*Refunds.*a shop can refund in parts/);
    expect(readConversationSearch()).toEqual({
      open: true,
      query: "refund",
      commentIds: new Set(["c1"]),
      times: ["2020-03-04T12:00:00Z"],
    });
    await user.click(screen.getByText("Refunds"));

    expect(onActivateSearchHit).toHaveBeenCalledWith(expect.objectContaining({ commentId: "c1" }));
    expect(overlayMarker()).not.toBeInTheDocument();
    expect(readConversationSearch().open).toBe(false);
    expect(searchInput()).toHaveValue("refund");
  });

  afterEach(() => {
    delete (window.navigator as { platform?: string }).platform;
  });

  it.each([
    ["Linux x86_64", "Ctrl+Enter in the input", (user: User) => user.keyboard("{Control>}{Enter}{/Control}")],
    ["MacIntel", "Cmd+Enter in the input", (user: User) => user.keyboard("{Meta>}{Enter}{/Meta}")],
    ["MacIntel", "the last row", (user: User) => user.click(screen.getByRole("button", { name: /^Ask Gerald/ }))],
  ])("SCH-FR-XNFR: on %s, %s asks the query on the Dashboard, and no results tab opens", async (platform, _name, ask) => {
    Object.defineProperty(window.navigator, "platform", { value: platform, configurable: true });
    const onOpenSearchResults = vi.fn();
    const user = userEvent.setup();
    render(<Harness onOpenSearchResults={onOpenSearchResults} />);
    await user.click(searchInput());
    // An empty query has no row, and its key asks nothing.
    expect(screen.queryByTestId("search-ask")).toBeNull();
    await user.keyboard("{Control>}{Enter}{/Control}{Meta>}{Enter}{/Meta}");
    expect(takeDashboardRequest()).toBeNull();
    onOpenSearchResults.mockClear();
    await user.keyboard("why two steps");

    await ask(user);

    expect(takeDashboardRequest()).toEqual({ kind: "ask", text: "why two steps" });
    expect(overlayMarker()).not.toBeInTheDocument();
    expect(onOpenSearchResults).not.toHaveBeenCalled();
  });
});

describe("keys of an IME composition (SNV-FR-PZJJ)", () => {
  it("SNV-FR-PZJJ: Enter that confirms a composition in the input opens no results tab", async () => {
    const onOpenSearchResults = vi.fn();
    const user = userEvent.setup();
    render(<Harness onOpenSearchResults={onOpenSearchResults} />);
    await streamResults(user, "a", threeHits());

    fireEvent.keyDown(searchInput(), { key: "Enter", isComposing: true });
    fireEvent.keyDown(searchInput(), { key: "Enter", keyCode: 229 });

    expect(onOpenSearchResults).not.toHaveBeenCalled();
    expect(overlayMarker()).toBeInTheDocument();
  });

  it("SNV-FR-PZJJ: Escape that drops a composition keeps the overlay open, and the next Escape closes it", async () => {
    const user = userEvent.setup();
    render(<Harness />);
    await streamResults(user, "a", threeHits());

    fireEvent.keyDown(searchInput(), { key: "Escape", isComposing: true });
    expect(overlayMarker()).toBeInTheDocument();

    fireEvent.keyDown(searchInput(), { key: "Escape" });
    await waitFor(() => expect(overlayMarker()).not.toBeInTheDocument());
  });
});

describe("the key hint of the search input (SNV-FR-OBPP, SCH-FR-BMTH)", () => {
  afterEach(() => {
    delete (window.navigator as { platform?: string }).platform;
  });

  const setPlatform = (value: string) =>
    Object.defineProperty(window.navigator, "platform", { value, configurable: true });

  it("SNV-FR-OBPP, SCH-FR-BMTH: macOS shows ⌘K", () => {
    setPlatform("MacIntel");
    render(<Harness />);
    const box = searchInput().closest(".search-input") as HTMLElement;
    expect(box.querySelector("kbd")).toHaveTextContent(/^⌘K$/);
  });

  it("SNV-FR-OBPP, SCH-FR-BMTH: Windows and Linux show Ctrl+K", () => {
    setPlatform("Linux x86_64");
    render(<Harness />);
    const box = searchInput().closest(".search-input") as HTMLElement;
    expect(box.querySelector("kbd")).toHaveTextContent(/^Ctrl\+K$/);
  });
});
