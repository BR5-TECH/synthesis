/**
 * EFR-FR-SROU – EFR-FR-DTSD: the view Find panel over a read-only view
 * (`../../specifications/ui/EFR-editor-find-replace.md`).
 *
 * jsdom has neither the CSS Custom Highlight API nor `scrollIntoView`, so both
 * are stubbed here and restored after each test.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useRef, useState } from "react";

vi.mock("../logging", () => ({ logDebug: vi.fn(), logWarn: vi.fn(), logInfo: vi.fn(), logError: vi.fn() }));

import { ViewFindBand } from "./ViewFindBand";
import { TabScrollScope } from "../hooks/useRememberedScroll";
import {
  patchViewFind,
  pruneViewFind,
  resetViewFindForTest,
  toggleViewFind,
  viewFindOf,
} from "../state/viewFind";

/** A stand-in for `Highlight`: it keeps the ranges it was given. */
class FakeHighlight {
  ranges: Range[];
  constructor(...ranges: Range[]) {
    this.ranges = ranges;
  }
}
const registry = new Map<string, FakeHighlight>();
const scrolled: Element[] = [];

function painted(name: string): string[] {
  return (registry.get(name)?.ranges ?? []).map((r) => r.toString());
}

beforeEach(() => {
  resetViewFindForTest();
  registry.clear();
  scrolled.length = 0;
  vi.stubGlobal("Highlight", FakeHighlight);
  vi.stubGlobal("CSS", { highlights: registry });
  Element.prototype.scrollIntoView = function (this: Element) {
    scrolled.push(this);
  };
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  delete (Element.prototype as { scrollIntoView?: unknown }).scrollIntoView;
});

/** A read-only view: a toggle between two renderings, under one tab. */
function View({ tabId = "t1", skip }: { tabId?: string; skip?: string }) {
  const ref = useRef<HTMLDivElement>(null);
  const [mode, setMode] = useState<"rich" | "source">("rich");
  return (
    <TabScrollScope tabId={tabId}>
      <button onClick={() => setMode(mode === "rich" ? "source" : "rich")}>switch</button>
      <ViewFindBand containerRef={ref} content={mode} skip={skip} />
      <div ref={ref} tabIndex={0} data-testid="content">
        {mode === "rich" ? (
          <>
            <h1>Alpha notes</h1>
            <p>
              The <strong>alpha</strong> step comes first.
            </p>
            <p>Then beta, then alpha again.</p>
          </>
        ) : (
          <pre>{"# Alpha notes\n**alpha** only here"}</pre>
        )}
      </div>
    </TabScrollScope>
  );
}

async function openAndType(query: string) {
  act(() => {
    toggleViewFind("t1");
  });
  const input = await screen.findByLabelText("Find");
  await userEvent.type(input, query);
}

describe("the view Find panel (EFR-FR-SROU)", () => {
  it("EFR-FR-SROU, EFR-FR-DPZH, EFR-FR-SOQM: ⌘F opens a Find panel with no replacement row and focus in the query; a second ⌘F closes it", async () => {
    render(<View />);
    expect(screen.queryByTestId("view-find-band")).not.toBeInTheDocument();

    act(() => {
      toggleViewFind("t1");
    });
    const panel = await screen.findByTestId("find-panel");
    expect(panel).toHaveAttribute("data-form", "find");
    expect(screen.queryByLabelText("Replace with")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Replace" })).not.toBeInTheDocument();
    expect(screen.getByLabelText("Find")).toHaveFocus();

    act(() => {
      toggleViewFind("t1");
    });
    expect(screen.queryByTestId("view-find-band")).not.toBeInTheDocument();
    // EFR-FR-DPZH: closing returns focus to the view's content.
    expect(screen.getByTestId("content")).toHaveFocus();
  });

  it("EFR-FR-NGUE, EFR-FR-NBQV: matches the rendered text and paints every match, the current one apart", async () => {
    render(<View />);
    await openAndType("alpha");

    // Case-insensitive literal by default (EFR-FR-DBOW): "Alpha", "alpha", "alpha".
    expect(screen.getByTestId("find-count")).toHaveTextContent("1/3");
    expect(painted("find-match--current")).toEqual(["Alpha"]);
    expect(painted("find-match")).toEqual(["alpha", "alpha"]);
    // The current match is brought into view.
    expect(scrolled[scrolled.length - 1]?.textContent).toBe("Alpha notes");
  });

  it("EFR-FR-DPZH, EFR-FR-NBQV: next and previous walk the matches, wrap at both ends, and bring each into view", async () => {
    render(<View />);
    await openAndType("alpha");
    const input = screen.getByLabelText("Find");

    await userEvent.type(input, "{Enter}");
    expect(screen.getByTestId("find-count")).toHaveTextContent("2/3");
    expect(scrolled[scrolled.length - 1]?.tagName).toBe("STRONG");
    await userEvent.type(input, "{Enter}{Enter}");
    expect(screen.getByTestId("find-count")).toHaveTextContent("1/3");
    await userEvent.type(input, "{Shift>}{Enter}{/Shift}");
    expect(screen.getByTestId("find-count")).toHaveTextContent("3/3");
    expect(painted("find-match--current")).toEqual(["alpha"]);
  });

  it("EFR-FR-DPZH: the query modes and an invalid pattern work as in the Editor's Find panel", async () => {
    render(<View />);
    await openAndType("alpha");
    // Smart case: an all-lower-case query stays insensitive…
    act(() => patchViewFind("t1", { mode: "smart_case" }));
    expect(screen.getByTestId("find-count")).toHaveTextContent("/3");
    act(() => patchViewFind("t1", { mode: "regex", query: "al(" }));
    expect(screen.getByTestId("find-count")).toHaveTextContent("Invalid pattern");
    expect(registry.size).toBe(0);
    act(() => patchViewFind("t1", { query: "Then,? beta" }));
    expect(screen.getByTestId("find-count")).toHaveTextContent("1/1");
  });

  it("EFR-FR-LJZV: a switch of the rendering recomputes the matches over the new text", async () => {
    render(<View />);
    await openAndType("alpha");
    expect(screen.getByTestId("find-count")).toHaveTextContent("1/3");

    await userEvent.click(screen.getByRole("button", { name: "switch" }));
    expect(await screen.findByText(/only here/)).toBeInTheDocument();
    // The re-read and the paint run in effects after the switch renders.
    await vi.waitFor(() => {
      expect(screen.getByTestId("find-count")).toHaveTextContent("/2");
      expect(painted("find-match--current").concat(painted("find-match")).sort()).toEqual([
        "Alpha",
        "alpha",
      ]);
    });
  });

  it("EFR-FR-NGUE: chrome the view names is not searched", async () => {
    render(<View skip="h1" />);
    await openAndType("alpha");
    expect(screen.getByTestId("find-count")).toHaveTextContent("1/2");
  });

  it("EFR-FR-NBQV: closing the panel removes the highlights", async () => {
    render(<View />);
    await openAndType("alpha");
    expect(registry.size).toBe(2);
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByTestId("view-find-band")).not.toBeInTheDocument();
    expect(registry.size).toBe(0);
  });

  it("EFR-FR-NBQV: without the highlight API the panel still counts and walks", async () => {
    vi.stubGlobal("CSS", {});
    render(<View />);
    await openAndType("alpha");
    expect(screen.getByTestId("find-count")).toHaveTextContent("1/3");
    await userEvent.type(screen.getByLabelText("Find"), "{Enter}");
    expect(screen.getByTestId("find-count")).toHaveTextContent("2/3");
    expect(registry.size).toBe(0);
  });

  it("EFR-FR-DTSD: the state belongs to the tab and goes when the tab leaves the strip", async () => {
    const { unmount } = render(<View />);
    await openAndType("alpha");
    unmount();

    // Another tab has its own, closed panel.
    render(<View tabId="t2" />);
    expect(screen.queryByTestId("view-find-band")).not.toBeInTheDocument();
    cleanup();

    // Returning to the first tab shows its panel with its query.
    render(<View />);
    expect(await screen.findByLabelText("Find")).toHaveValue("alpha");
    expect(screen.getByTestId("find-count")).toHaveTextContent("1/3");
    cleanup();

    act(() => pruneViewFind(new Set(["t2"])));
    expect(viewFindOf("t1")).toEqual({ form: null, query: "", mode: "literal_insensitive" });
  });
});

describe("the view Find panel, further cases", () => {
  /**
   * A view whose container is no focus stop, like a Rich reading or a
   * comparison. "before" adds a match ahead of the others; "after" adds text
   * after every match.
   */
  function PlainView({ tabId = "t1" }: { tabId?: string }) {
    const ref = useRef<HTMLDivElement>(null);
    const [before, setBefore] = useState(false);
    const [after, setAfter] = useState(false);
    return (
      <TabScrollScope tabId={tabId}>
        <button onClick={() => setBefore(true)}>prepend</button>
        <button onClick={() => setAfter(true)}>append</button>
        <ViewFindBand containerRef={ref} content="fixed" />
        <div ref={ref} data-testid="plain">
          {before && <p>alpha zero</p>}
          <p>alpha one</p>
          <p>alpha two</p>
          {after && <p>trailing text</p>}
        </div>
      </TabScrollScope>
    );
  }

  it("EFR-FR-DPZH: the close control closes the panel and returns focus to content that is no focus stop of its own", async () => {
    render(<PlainView />);
    await openAndType("alpha");
    await userEvent.click(screen.getByRole("button", { name: "Close find" }));
    expect(screen.queryByTestId("view-find-band")).not.toBeInTheDocument();
    expect(screen.getByTestId("plain")).toHaveFocus();
  });

  it("EFR-FR-LJZV: a change the view makes to its own DOM recomputes the matches", async () => {
    render(<PlainView />);
    await openAndType("alpha");
    expect(screen.getByTestId("find-count")).toHaveTextContent("1/2");

    await userEvent.click(screen.getByRole("button", { name: "prepend" }));
    await vi.waitFor(() => expect(screen.getByTestId("find-count")).toHaveTextContent("/3"));
  });

  it("EFR-FR-LJZV, EFR-FR-NBQV: after a content change the current match follows EFR-FR-EVHJ and the view does not move", async () => {
    render(<PlainView />);
    await openAndType("alpha");
    await userEvent.type(screen.getByLabelText("Find"), "{Enter}");
    expect(screen.getByTestId("find-count")).toHaveTextContent("2/2");
    expect(painted("find-match--current")).toEqual(["alpha"]);
    scrolled.length = 0;

    // A match appears ahead of the current one. The match at the old offset
    // is gone, so the current match becomes the nearest one after that offset
    // (EFR-FR-EVHJ), and nothing scrolls.
    await userEvent.click(screen.getByRole("button", { name: "prepend" }));
    // The counter renders before the effect that paints, so wait for both.
    await vi.waitFor(() => {
      expect(screen.getByTestId("find-count")).toHaveTextContent("2/3");
      const current = registry.get("find-match--current")?.ranges[0];
      expect(current?.startContainer.parentElement).toHaveTextContent("alpha one");
    });
    expect(scrolled).toEqual([]);

    // Text after every match changes nothing and scrolls nothing either.
    await userEvent.click(screen.getByRole("button", { name: "append" }));
    await screen.findByText("trailing text");
    expect(screen.getByTestId("find-count")).toHaveTextContent("2/3");
    expect(scrolled).toEqual([]);

    // The next step is the author's again, and the view follows it.
    await userEvent.type(screen.getByLabelText("Find"), "{Enter}");
    expect(screen.getByTestId("find-count")).toHaveTextContent("3/3");
    expect(scrolled[scrolled.length - 1]).toHaveTextContent("alpha two");
  });

  it("EFR-FR-DPZH, EFR-FR-NBQV, EFR-FR-DTSD: the mode toggles and previous-match work from the panel, and the mode stays with the tab", async () => {
    const { unmount } = render(<View />);
    await openAndType("Alpha");
    expect(screen.getByTestId("find-count")).toHaveTextContent("1/3");

    // aA: smart case — a query with a capital matches that case alone.
    const toggles = within(screen.getByTestId("find-mode-toggles")).getAllByRole("radio");
    await userEvent.click(toggles.find((r) => r.textContent?.startsWith("aA"))!);
    expect(screen.getByTestId("find-count")).toHaveTextContent("1/1");
    expect(viewFindOf("t1").mode).toBe("smart_case");

    await userEvent.click(toggles.find((r) => r.textContent?.startsWith("Aa"))!);
    expect(screen.getByTestId("find-count")).toHaveTextContent("1/3");
    scrolled.length = 0;
    await userEvent.click(screen.getByRole("button", { name: /previous/i }));
    expect(screen.getByTestId("find-count")).toHaveTextContent("3/3");
    expect(scrolled[scrolled.length - 1]).toHaveTextContent("Then beta, then alpha again.");

    await userEvent.click(toggles.find((r) => r.textContent?.startsWith(".*"))!);
    unmount();
    render(<View />);
    expect(await screen.findByLabelText("Find")).toHaveValue("Alpha");
    expect(viewFindOf("t1").mode).toBe("regex");
  });

  it("EFR-FR-DTSD: outside a tab the panel never opens", () => {
    function NoTab() {
      const ref = useRef<HTMLDivElement>(null);
      return (
        <>
          <ViewFindBand containerRef={ref} content="x" />
          <div ref={ref}>alpha</div>
        </>
      );
    }
    render(<NoTab />);
    act(() => {
      toggleViewFind("t1");
    });
    expect(screen.queryByTestId("view-find-band")).not.toBeInTheDocument();
    expect(registry.size).toBe(0);
  });
});
