/**
 * The viewer of the new diagram of a diagram hunk (`EDT-editor.md` EDT-FR-QWNB;
 * `DCR-draft-change-review.md` DCR-FR-TLXH, DCR-FR-GAFN, DCR-FR-UKMP).
 *
 * Driven through the store, as the review that owns the hunk drives it.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";

vi.mock("mermaid", async () => (await import("../../test/mermaidMock")).mermaidModule);
vi.mock("@xyflow/react", async (importOriginal) =>
  (await import("../../test/calmMock")).xyflowModule(await importOriginal()),
);

import { DiagramComparisonHost } from "./index";
import {
  closeComparison,
  closeDiagramEditor,
  openComparison,
  resetDiagramEditorForTest,
  setDiagramEditorOpening,
  updateComparison,
  type ComparisonContent,
} from "./store";
import { resetMermaidMock } from "../../test/mermaidMock";
import { resetMermaidForTest } from "../markdownMermaidRender";
import { resetLogBufferForTest } from "../../logging";
import { readCalm, resetCalmForTest } from "../../calm/read";
import { CALM_TEMPLATES } from "../../calm/templates";

const OLD = "flowchart TD\n  A --> B";
const NEW = "flowchart TD\n  A --> B\n  B --> C";
const CALM_NEW = CALM_TEMPLATES.find((t) => t.key === "flow")!.source;

function content(over: Partial<ComparisonContent> = {}): ComparisonContent {
  return {
    hunkId: "h1",
    kind: "mermaid",
    oldSource: OLD,
    newSource: NEW,
    canReject: true,
    acceptBlocked: null,
    busy: false,
    error: null,
    onAccept: vi.fn(async () => true),
    onReject: vi.fn(async () => true),
    ...over,
  };
}

function zoom(
  c: ComparisonContent,
  opener: HTMLElement | null = null,
  fallback: HTMLElement | null = null,
) {
  act(() => openComparison("review:p1", "pending", c, opener, fallback, "zoom"));
}

const viewer = () => screen.getByRole("dialog", { name: "View Mermaid diagram" });

async function drawnSource(): Promise<string> {
  const svg = await waitFor(() => {
    const found = viewer().querySelector(".mermaid-diagram svg");
    expect(found).not.toBeNull();
    return found as SVGElement;
  });
  return svg.getAttribute("data-source") ?? "";
}

beforeEach(async () => {
  resetLogBufferForTest();
  resetCalmForTest();
  await readCalm(CALM_NEW);
  resetMermaidForTest();
  resetMermaidMock();
  resetDiagramEditorForTest();
  document.documentElement.removeAttribute("data-theme");
  render(<DiagramComparisonHost />);
});

afterEach(() => {
  cleanup();
  document.documentElement.removeAttribute("data-theme");
});

describe("what the viewer shows (EDT-FR-QWNB, DCR-FR-TLXH)", () => {
  it("EDT-FR-QWNB, DCR-FR-TLXH: shows the new diagram alone, in a modal viewer with the zoom readout, Fit, and Close", async () => {
    zoom(content());
    expect(viewer()).toHaveAttribute("aria-modal", "true");
    expect(screen.getByTestId("diagram-viewer-scrim")).toBeInTheDocument();
    expect(await drawnSource()).toBe(NEW);
    expect(screen.queryByRole("dialog", { name: "Compare diagrams" })).toBeNull();
    expect(within(viewer()).getByTestId("diagram-viewer-zoom")).toBeInTheDocument();
    expect(within(viewer()).getByRole("button", { name: "Fit to window" })).toBeInTheDocument();
    expect(within(viewer()).getByRole("button", { name: "Close" })).toBeInTheDocument();
  });

  it("DCR-FR-TLXH: holds no Accept and no Reject", () => {
    zoom(content());
    expect(within(viewer()).queryByRole("button", { name: "Accept" })).toBeNull();
    expect(within(viewer()).queryByRole("button", { name: "Reject" })).toBeNull();
  });

  it("EDT-FR-QWNB: an empty new source says there is no diagram, and the viewer stays open", () => {
    zoom(content({ newSource: "  " }));
    expect(within(viewer()).getByText("No diagram to show")).toBeInTheDocument();
    expect(within(viewer()).getByRole("button", { name: "Close" })).toBeInTheDocument();
  });

  it("EDT-FR-QWNB, EDT-FR-ELUJ: in the failure view the focus is in the view, and Escape and Close close the viewer", async () => {
    zoom(content({ newSource: "flowchart TD\n  INVALID" }));
    const alert = await within(viewer()).findByRole("alert");
    const failure = alert.closest<HTMLElement>(".diagram-viewer__failure");
    expect(failure).not.toBeNull();
    expect(failure).toHaveFocus();
    fireEvent.keyDown(failure as HTMLElement, { key: "Escape" });
    expect(screen.queryByRole("dialog")).toBeNull();
    zoom(content({ newSource: "flowchart TD\n  INVALID" }));
    await within(viewer()).findByRole("alert");
    fireEvent.click(within(viewer()).getByRole("button", { name: "Close" }));
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("EDT-FR-QWNB: a CALM source that does not read closes with Escape too", async () => {
    zoom(content({ kind: "calm", newSource: "{ not json" }));
    const calm = screen.getByRole("dialog", { name: "View CALM architecture" });
    const alert = await within(calm).findByRole("alert");
    const failure = alert.closest<HTMLElement>(".diagram-viewer__failure");
    // The focus moves in an effect after the alert is drawn, so wait for it.
    await waitFor(() => expect(failure).toHaveFocus());
    fireEvent.keyDown(failure as HTMLElement, { key: "Escape" });
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("EDT-FR-QWNB: moves the focus into the diagram area", () => {
    zoom(content());
    expect(within(viewer()).getByRole("img", { name: "Mermaid diagram" })).toHaveFocus();
  });

  it("DCR-FR-TLXH, CAD-FR-LLNQ: a CALM diagram opens the CALM viewer", async () => {
    zoom(content({ kind: "calm", oldSource: null, newSource: CALM_NEW }));
    const calm = screen.getByRole("dialog", { name: "View CALM architecture" });
    expect(await within(calm).findByTestId("calm-flow")).toBeInTheDocument();
    expect(within(calm).getAllByText("Payment gateway").length).toBeGreaterThan(0);
    expect(within(calm).queryByRole("button", { name: "Accept" })).toBeNull();
  });

  it("EDT-FR-QWNB, DCR-FR-TLXH: a source that does not render shows its source and the message, and the viewer stays open", async () => {
    zoom(content({ newSource: "flowchart TD\n  INVALID <script>x</script>" }));
    expect(await within(viewer()).findByRole("alert")).toHaveTextContent("Diagram error");
    expect(viewer()).toHaveTextContent("INVALID <script>x</script>");
    expect(viewer().querySelector("script")).toBeNull();
    expect(within(viewer()).getByRole("button", { name: "Close" })).toBeInTheDocument();
  });

  it("EDT-FR-QWNB: a CALM source that does not read shows its source and the message, and the viewer stays open", async () => {
    zoom(content({ kind: "calm", newSource: "{ not json" }));
    const calm = screen.getByRole("dialog", { name: "View CALM architecture" });
    expect(await within(calm).findByRole("alert")).toBeInTheDocument();
    expect(calm).toHaveTextContent("{ not json");
  });

  it("EDT-FR-QWNB: a source that stops rendering and then renders again draws the diagram again", async () => {
    zoom(content());
    expect(await drawnSource()).toBe(NEW);
    act(() => updateComparison("review:p1", content({ newSource: "flowchart TD\n  INVALID" })));
    expect(await within(viewer()).findByRole("alert")).toBeInTheDocument();
    const fixed = "flowchart TD\n  A --> Z";
    act(() => updateComparison("review:p1", content({ newSource: fixed })));
    expect(await drawnSource()).toBe(fixed);
    expect(within(viewer()).queryByRole("alert")).toBeNull();
  });

  it("EDT-FR-QWNB, EDT-FR-MZIF: the drawing keeps its zoom and its focus after the source failed and rendered again", async () => {
    zoom(content());
    await drawnSource();
    const area = within(viewer()).getByRole("img", { name: "Mermaid diagram" });
    act(() => updateComparison("review:p1", content({ newSource: "flowchart TD\n  INVALID" })));
    expect(await within(viewer()).findByRole("alert")).toBeInTheDocument();
    act(() => updateComparison("review:p1", content({ newSource: NEW })));
    await drawnSource();
    // The same area took the drawing back, so what the viewer bound to it still holds.
    expect(within(viewer()).getByRole("img", { name: "Mermaid diagram" })).toBe(area);
    area.focus();
    fireEvent.keyDown(area, { key: "+" });
    expect(within(viewer()).getByTestId("diagram-viewer-zoom").textContent).not.toBe("100%");
  });

  it("EDT-FR-QWNB: in the failure view the arrow keys are left to the text", async () => {
    zoom(content({ newSource: "flowchart TD\n  INVALID" }));
    await within(viewer()).findByRole("alert");
    const notPrevented = fireEvent.keyDown(viewer(), { key: "ArrowDown" });
    expect(notPrevented).toBe(true);
  });
});

describe("following the proposal (DCR-FR-TLXH, DCR-FR-GAFN)", () => {
  it("DCR-FR-GAFN, DCR-FR-TLXH: an update of the hunk draws the new source and keeps the viewer open", async () => {
    zoom(content());
    expect(await drawnSource()).toBe(NEW);
    const next = "flowchart TD\n  A --> B\n  B --> D";
    act(() => updateComparison("review:p1", content({ newSource: next })));
    await waitFor(() =>
      expect(viewer().querySelector(".mermaid-diagram svg")?.getAttribute("data-source")).toBe(next),
    );
    expect(viewer()).toBeInTheDocument();
  });

  it("DCR-FR-TLXH: an update that leaves the hunk without a new diagram closes the viewer", () => {
    zoom(content());
    act(() => updateComparison("review:p1", content({ newSource: null })));
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("DCR-FR-GAFN: a hunk decided elsewhere closes the viewer", () => {
    zoom(content());
    act(() => closeComparison("hunk-decided"));
    expect(screen.queryByRole("dialog")).toBeNull();
  });
});

describe("closing and focus (DCR-FR-TLXH, DCR-FR-UKMP, EDT-FR-QWNB)", () => {
  it("EDT-FR-QWNB: Escape and Close close the viewer", () => {
    zoom(content());
    fireEvent.keyDown(within(viewer()).getByRole("img", { name: "Mermaid diagram" }), {
      key: "Escape",
    });
    expect(screen.queryByRole("dialog")).toBeNull();
    zoom(content());
    fireEvent.click(within(viewer()).getByRole("button", { name: "Close" }));
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("EDT-FR-QWNB: a click on the scrim does nothing", () => {
    zoom(content());
    fireEvent.mouseDown(screen.getByTestId("diagram-viewer-scrim"));
    fireEvent.click(screen.getByTestId("diagram-viewer-scrim"));
    expect(viewer()).toBeInTheDocument();
  });

  it("DCR-FR-TLXH, DCR-FR-UKMP: on close, the focus returns to the Zoom button", () => {
    const opener = document.createElement("button");
    document.body.append(opener);
    zoom(content(), opener);
    act(() => closeComparison("close"));
    expect(opener).toHaveFocus();
    opener.remove();
  });

  it("DCR-FR-TLXH, DCR-FR-UKMP: where the Zoom button is gone on close, the focus goes to the document column", () => {
    const opener = document.createElement("button");
    const column = document.createElement("div");
    document.body.append(column, opener);
    zoom(content(), opener, column);
    opener.remove();
    act(() => closeComparison("hunk-decided"));
    expect(column).toHaveFocus();
    column.remove();
  });

  it("DCR-FR-TLXH, EDT-FR-TOVY: opening it runs the window's opening rule, and another overlay that opens closes it", () => {
    const opening = vi.fn();
    setDiagramEditorOpening(opening);
    zoom(content());
    expect(opening).toHaveBeenCalledTimes(1);
    act(() => closeDiagramEditor("other-overlay"));
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("DCR-FR-TLXH, EDT-FR-TOVY: opening the pop-up replaces the viewer, and opening the viewer replaces the pop-up", () => {
    zoom(content());
    act(() => openComparison("review:p1", "pending", content(), null, null, "compare"));
    expect(screen.queryByRole("dialog", { name: "View Mermaid diagram" })).toBeNull();
    expect(screen.getByRole("dialog", { name: "Compare diagrams" })).toBeInTheDocument();
    zoom(content());
    expect(screen.queryByRole("dialog", { name: "Compare diagrams" })).toBeNull();
    expect(viewer()).toBeInTheDocument();
  });
});
