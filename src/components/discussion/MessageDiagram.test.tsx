/**
 * A diagram of a conversation and its viewer (`CMT-comments.md` CMT-FR-WFWM,
 * CMT-FR-CSMS; `EDT-editor.md` EDT-FR-VKHL, EDT-FR-TOVY). The viewer itself is
 * tested in `../DiagramEditor/ProposedViewer.test.tsx`.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

vi.mock("mermaid", async () => (await import("../../test/mermaidMock")).mermaidModule);
vi.mock("@xyflow/react", async (importOriginal) =>
  (await import("../../test/calmMock")).xyflowModule(await importOriginal()),
);

import { readCalm, resetCalmForTest } from "../../calm/read";
import { CALM_TEMPLATES } from "../../calm/templates";
import { resetLogBufferForTest } from "../../logging";
import { holdNextRender, resetMermaidMock } from "../../test/mermaidMock";
import { DiagramComparisonHost, DiagramSourceHost } from "../DiagramEditor";
import {
  closeDiagramEditor,
  openComparison,
  openDiagramSource,
  resetDiagramEditorForTest,
  setDiagramEditorOpening,
  type ComparisonContent,
} from "../DiagramEditor/store";
import { resetMermaidForTest } from "../markdownMermaidRender";
import { MessageDiagram } from "./MessageDiagram";

const FLOW = "flowchart TD\n  A --> B";
const CALM = CALM_TEMPLATES.find((t) => t.key === "flow")!.source;

const view = () => screen.findByRole("button", { name: "View diagram" });
const viewer = () => screen.queryByRole("dialog");

function show(kind: "mermaid" | "calm", source: string) {
  return render(
    <>
      <MessageDiagram kind={kind} source={source} />
      <DiagramSourceHost />
      <DiagramComparisonHost />
    </>,
  );
}

beforeEach(async () => {
  resetLogBufferForTest();
  resetCalmForTest();
  await readCalm(CALM);
  resetMermaidForTest();
  resetMermaidMock();
  resetDiagramEditorForTest();
  document.documentElement.removeAttribute("data-theme");
});

afterEach(() => {
  cleanup();
  document.documentElement.removeAttribute("data-theme");
});

describe("the View button of a diagram in a message", () => {
  it.each([
    [
      "mermaid",
      FLOW,
      "View Mermaid diagram",
      (dialog: HTMLElement) =>
        waitFor(() => expect(dialog.querySelector("svg[data-source]")).toHaveAttribute("data-source", FLOW)),
    ],
    [
      "calm",
      CALM,
      "View CALM architecture",
      async (dialog: HTMLElement) => {
        const canvas = await within(dialog).findByTestId("calm-flow");
        expect(within(canvas).getAllByText("Payment gateway")).not.toHaveLength(0);
      },
    ],
  ] as const)(
    "CMT-FR-CSMS, EDT-FR-VKHL: opens the viewer of a %s source, and Escape gives the focus back",
    async (kind, source, name, drawsSource) => {
      show(kind, source);
      await userEvent.click(await view());
      const dialog = await screen.findByRole("dialog", { name });
      await drawsSource(dialog);
      await userEvent.keyboard("{Escape}");
      expect(viewer()).toBeNull();
      expect(await view()).toHaveFocus();
    },
  );

  it.each([
    ["Enter", { key: "Enter" }, true],
    ["Space", { key: " " }, true],
    ["a held key", { key: "Enter", repeat: true }, false],
    ["another key", { key: "a" }, false],
  ])("CMT-FR-CSMS: %s opens the viewer, or does nothing", async (_name, init, opens) => {
    show("mermaid", FLOW);
    const button = await view();
    expect(button).toHaveAttribute("tabindex", "0");
    expect(button).toHaveAttribute("title", "View diagram");
    fireEvent.keyDown(button, init);
    expect(viewer() !== null).toBe(opens);
  });

  it("EDT-FR-VKHL: the focus goes back also when the theme changed while the viewer was open", async () => {
    show("mermaid", FLOW);
    const first = await view();
    await userEvent.click(first);
    const held = holdNextRender();
    act(() => document.documentElement.setAttribute("data-theme", "dark"));
    // The figure draws its View button again with the diagram of the new theme.
    await waitFor(() => expect(first.isConnected).toBe(false));
    held.release();
    await view();
    await userEvent.keyboard("{Escape}");
    expect(await view()).toHaveFocus();
  });
});

describe("a diagram that does not show", () => {
  it("CMT-FR-WFWM, CMT-FR-CSMS: the source shows with no View button while the diagram renders", async () => {
    const held = holdNextRender();
    const { container } = show("mermaid", FLOW);
    expect(container.querySelector("pre code")?.textContent).toBe(FLOW);
    expect(screen.queryByRole("button")).toBeNull();
    held.release();
    expect(await view()).toBeInTheDocument();
    expect(container.querySelector("pre code")).toBeNull();
  });

  it.each([
    ["mermaid", "flowchart TD\n  INVALID"],
    ["calm", "{ nope"],
  ] as const)(
    "CMT-FR-WFWM, CMT-FR-CSMS: a %s source that is not valid shows with its error and no View button",
    async (kind, source) => {
      const { container } = show(kind, source);
      expect(await screen.findByText(/^Diagram error: /)).toBeInTheDocument();
      expect(container.querySelector("pre code")?.textContent).toBe(source);
      expect(screen.queryByRole("button")).toBeNull();
    },
  );
});

describe("the viewer among the other overlays", () => {
  const content = { hunkId: "h1", kind: "mermaid", oldSource: FLOW, newSource: FLOW } as ComparisonContent;
  const compare = () => act(() => openComparison("review:p1", "pending", content, null, null));
  const open = (source = FLOW) => act(() => openDiagramSource("mermaid", source, null));

  it("EDT-FR-TOVY, SNV-FR-56: at most one diagram overlay is open", async () => {
    render(
      <>
        <DiagramSourceHost />
        <DiagramComparisonHost />
      </>,
    );
    const opening = vi.fn();
    setDiagramEditorOpening(opening);

    compare();
    open();
    expect(screen.getAllByRole("dialog")).toEqual([
      screen.getByRole("dialog", { name: "View Mermaid diagram" }),
    ]);
    expect(opening).toHaveBeenCalledTimes(2);

    open("flowchart TD\n  X --> Y");
    await waitFor(() =>
      expect(screen.getByRole("dialog").querySelector("svg[data-source]")).toHaveAttribute(
        "data-source",
        "flowchart TD\n  X --> Y",
      ),
    );

    compare();
    expect(screen.getAllByRole("dialog")).toEqual([
      screen.getByRole("dialog", { name: "Compare diagrams" }),
    ]);

    open();
    act(() => closeDiagramEditor("window"));
    expect(viewer()).toBeNull();
  });
});
