/**
 * The document card, the document view, and its dialogs together
 * (`ASF-agent-surfaces.md` ASF-FR-AQSG, `SDV-surface-document-view.md`). The
 * backend is a strict `invoke` mock routed by command name.
 */
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));
vi.mock("mermaid", async () => (await import("../../test/mermaidMock")).mermaidModule);

import { ConversationViewHosts } from ".";
import { AgentSurfacePanel } from "../AgentSurface";
import { resetSurfaceModelsForTest } from "../AgentSurface/model";
import { resetSurfaceRenderersForTest } from "../AgentSurface/a2ui/SurfaceRenderer";
import { resetDiagramEditorForTest } from "../DiagramEditor/store";
import { ReopenHostContext } from "../discussion/MessageDiagram";
import { ExportDialogHost } from "../ExportDialog";
import { setWindowLinkOpener } from "../linkFollow";
import { MainBranchWriteHost } from "../MainBranchWrite";
import { resetMermaidForTest } from "../markdownMermaidRender";
import { flushLogs, resetLogBufferForTest } from "../../logging";
import { clearConversationThreads } from "../../state/conversationThreads";
import { closeExportDialog, resetExportDialogForTest, setExportDialogOpening } from "../../state/exportDialog";
import {
  backendReads,
  dismissMainBranchWrite,
  resetMainBranchWriteRequestsForTest,
  setBranchWriteGuardReadsForTest,
  setMainBranchWriteOpening,
} from "../../state/mainBranchWrite";
import {
  closeSurfaceDocument,
  resetSurfaceDocumentForTest,
  setSurfaceDocumentOpening,
  toggleSurfaceDocumentFind,
} from "../../state/surfaceDocument";
import { installFakeScroll } from "../../test/fakeScroll";
import { resetMermaidMock } from "../../test/mermaidMock";
import { THREAD, loadedPanel, routeInvoke, surfaceOf, type Handler } from "../../test/agentSurfaceSupport";
import type { AgentSurface, TreeNode } from "../../types";

const SOURCE = [
  "Coverage is good. See [the design](docs/HLD.md) and [the site](https://example.com).",
  "```mermaid\nflowchart TD\n  A --> B\n```",
  "## Findings\n\n| Area | State |\n| --- | --- |\n| Merge | At risk |",
].join("\n\n");

const NODE = { id: "docs/coverage.md", name: "coverage.md", path: "docs/coverage.md" } as TreeNode;

let handlers: Record<string, Handler> = {};
let restoreScroll = () => {};
const onSaved = vi.fn();
const openFile = vi.fn();
const folders = { folders: [{ path: "docs", label: "docs" }], ensureFresh: vi.fn() };

const report = (over: Partial<AgentSurface> = {}, source = SOURCE) =>
  surfaceOf([{ id: "root", component: "Document", title: "Coverage", source }], {}, over);

beforeAll(async () => {
  await import("../AgentSurface/a2ui/SurfaceRenderer");
  const { discussionCatalog } = await import("../AgentSurface/a2ui/catalog");
  discussionCatalog();
});

beforeEach(() => {
  restoreScroll = installFakeScroll();
  resetLogBufferForTest();
  resetSurfaceModelsForTest();
  resetSurfaceRenderersForTest();
  resetMermaidForTest();
  resetMermaidMock();
  resetDiagramEditorForTest();
  resetSurfaceDocumentForTest();
  resetExportDialogForTest();
  resetMainBranchWriteRequestsForTest();
  clearConversationThreads();
  onSaved.mockReset();
  openFile.mockReset();
  invokeMock.mockReset();
  handlers = { load_export_preference: () => null };
  routeInvoke(invokeMock, handlers);
  setWindowLinkOpener({
    roots: ["/work"],
    openFile,
    takePendingFragment: () => null,
    activeFileChanged: () => {},
  });
  // SNV-FR-56: what the shell does when one of these overlays opens.
  const closeOthers = () => {
    closeSurfaceDocument("other-overlay");
    dismissMainBranchWrite();
  };
  setSurfaceDocumentOpening(closeOthers);
  setExportDialogOpening(closeOthers);
  setMainBranchWriteOpening(closeOthers);
});

afterEach(() => {
  cleanup();
  restoreScroll();
  setWindowLinkOpener(null);
});

async function mount(record: AgentSurface = report(), reopen: (() => void) | null = null) {
  handlers.get_agent_surface = () => record;
  render(
    <>
      <ReopenHostContext.Provider value={reopen}>
        <AgentSurfacePanel attachment={{ kind: "agentSurface", surfaceId: record.id }} threadId={THREAD} />
      </ReopenHostContext.Provider>
      <ConversationViewHosts projectFolders={folders} onSaved={onSaved} />
      <ExportDialogHost />
      <MainBranchWriteHost />
    </>,
  );
  const panel = await loadedPanel(screen.getByTestId);
  return { panel, view: within(panel).getByRole("button", { name: "View document" }) };
}

const theView = () => screen.queryByRole("dialog", { name: "Coverage" });
const saveDialog = () => screen.queryByRole("dialog", { name: "Save to project" });
const nameField = () => screen.getByLabelText<HTMLInputElement>("Name");

async function openSave() {
  fireEvent.click((await mount()).view);
  fireEvent.click(screen.getByRole("button", { name: "Save to project" }));
}

describe("the document card", () => {
  it("ASF-FR-AQSG, ASF-FR-UDLC: shows the title and an inert start of the text", async () => {
    const { panel } = await mount();
    const card = within(panel).getByRole("article", { name: "Coverage" });
    const preview = within(card).getByTestId("surface-document-preview");
    expect(preview.textContent).toContain("Coverage is good.");
    expect(preview.querySelector("table")).not.toBeNull();
    expect(preview.querySelector("[inert]")).not.toBeNull();
    // The diagram of the preview has no View button of its own.
    await waitFor(() => expect(preview.querySelector("svg")).not.toBeNull());
    expect(preview.querySelector(".mermaid-view")).toBeNull();
    expect(preview.dataset.faded).toBeUndefined();
  });

  it("ASF-FR-UDLC: fades where the preview leaves text out", async () => {
    const { panel } = await mount(report({}, `${"word ".repeat(400)}\n\nMore.`));
    expect(within(panel).getByTestId("surface-document-preview").dataset.faded).toBe("true");
  });

  it("ASF-FR-AZWN, SDV-FR-MFPS: opens from a panel that takes no input", async () => {
    const { panel, view } = await mount(
      report({
        state: "submitted",
        submission: {
          name: "x", sourceComponentId: "root", context: {}, dataModel: {}, commentId: "c",
          by: { kind: "human", login: "me" }, at: "2026-01-01T00:00:00Z",
        },
      }),
    );
    fireEvent.keyDown(view, { key: "Enter" });
    expect(theView()).not.toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(theView()).toBeNull();
    fireEvent.click(within(panel).getByTestId("surface-document-preview"));
    expect(theView()).not.toBeNull();
  });
});

describe("the document view", () => {
  it("SDV-FR-JEQZ, SDV-FR-LGNV, SDV-FR-LCWQ, SDV-FR-HBNH, SDV-FR-OYRC: reads the text and gives the focus back", async () => {
    const { view } = await mount();
    fireEvent.click(view);
    const dialog = theView()!;
    const text = await within(dialog).findByRole("region", { name: "Document text" });
    await waitFor(() => expect(text.textContent).toContain("Findings"));
    expect(document.activeElement).toBe(text);
    expect(text.querySelector('[contenteditable="true"]')).toBeNull();
    expect(within(dialog).getByRole("button", { name: "Table of contents" })).toBeTruthy();
    expect(within(dialog).queryByRole("button", { name: /bold/i })).toBeNull();
    // SDV-FR-JRPK: the diagram draws and is inert.
    await waitFor(() => expect(text.querySelector(".mermaid-diagram svg")).not.toBeNull());
    expect(text.querySelector(".mermaid-view, .mermaid-edit")).toBeNull();
    fireEvent.keyDown(text, { key: "Escape" });
    expect(theView()).toBeNull();
    await waitFor(() => expect(document.activeElement).toBe(view));
  });

  it("SDV-FR-JNYV: draws an image of the text and a file of the project, and asks for no other", async () => {
    const pixel = "data:image/png;base64,iVBORw0KGgo=";
    const source = `![mine](${pixel})\n\n![web](https://example.com/a.png)\n\n![file](docs/a.png)`;
    handlers.read_document_image = () => ({ mediaType: "image/png", data: "QUJD" });
    fireEvent.click((await mount(report({}, source))).view);
    await waitFor(() =>
      expect(theView()!.querySelector('img[src="data:image/png;base64,QUJD"]')).not.toBeNull(),
    );
    // A report is no file, so the path is relative to the project root.
    expect(invokeMock).toHaveBeenCalledWith("read_document_image", {
      document: null,
      destination: "docs/a.png",
    });
    // All three images are there, and the web image is a placeholder.
    // The editor can add empty ones of its own.
    await waitFor(() => expect(theView()!.querySelector(`img[src="${pixel}"]`)).not.toBeNull());
    await waitFor(() => expect(theView()!.querySelectorAll("img").length).toBeGreaterThanOrEqual(3));
    const sources = [...document.querySelectorAll("img")].map((img) => img.getAttribute("src") ?? "");
    // The placeholder draws from its own bytes.
    expect(sources.filter((src) => src !== "" && !src.startsWith("data:image/"))).toEqual([]);
  });

  it("SDV-FR-CWGF, SDV-FR-HBNH: Escape closes Find first, and then the view, and the text gets the focus back", async () => {
    // The frontmatter has a field of its own, which is not the text.
    fireEvent.click((await mount(report({}, `---\na: 1\n---\n${SOURCE}`))).view);
    const text = await within(theView()!).findByRole("region", { name: "Document text" });
    for (const close of [
      () => act(() => toggleSurfaceDocumentFind()),
      () => fireEvent.keyDown(screen.getByTestId("find-panel"), { key: "Escape" }),
    ]) {
      act(() => toggleSurfaceDocumentFind());
      await screen.findByTestId("find-panel");
      close();
      await waitFor(() => expect(screen.queryByTestId("find-panel")).toBeNull());
      await waitFor(() => expect(document.activeElement).toBe(text));
    }
    expect(theView()).not.toBeNull();
    fireEvent.keyDown(theView()!, { key: "Escape" });
    expect(theView()).toBeNull();
  });

  it("SDV-FR-SCQM: a file link opens the file from the root, and closes the view only for a file that exists", async () => {
    fireEvent.click((await mount()).view);
    const link = await within(theView()!).findByText("the design");
    fireEvent.click(link);
    expect(openFile).toHaveBeenCalledWith("docs/HLD.md", null, expect.any(Function));
    expect(theView()).not.toBeNull();
    act(() => openFile.mock.calls[0][2]());
    expect(theView()).toBeNull();
  });

  it("SDV-FR-OTNY, GPR-FR-QOLQ: only a close by the author opens the host again", async () => {
    const reopen = vi.fn();
    const { view } = await mount(report(), reopen);
    for (const reason of ["other-overlay", "link", "saved", "window"] as const) {
      fireEvent.click(view);
      act(() => closeSurfaceDocument(reason));
      expect(reopen, reason).not.toHaveBeenCalled();
    }
    fireEvent.click(view);
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(reopen).toHaveBeenCalledTimes(1);
  });
});

describe("Save to project", () => {
  it("SDV-FR-JUWO, SDV-FR-HXGI, SDV-FR-ORCD: saves under the chosen name and opens the file", async () => {
    handlers.save_surface_document = () => NODE;
    await openSave();
    expect(theView()).toBeNull();
    expect(nameField().value).toBe("coverage.md");
    fireEvent.change(nameField(), { target: { value: "a/b" } });
    expect(screen.getByRole<HTMLButtonElement>("button", { name: "Save" }).disabled).toBe(true);
    fireEvent.change(nameField(), { target: { value: " coverage " } });
    fireEvent.change(screen.getByLabelText("Location"), { target: { value: "docs" } });
    fireEvent.keyDown(nameField(), { key: "Enter" });
    await waitFor(() => expect(onSaved).toHaveBeenCalledWith(NODE));
    expect(invokeMock).toHaveBeenCalledWith("save_surface_document", {
      surfaceId: "s-1", componentId: "root", location: "docs", name: "coverage.md",
    });
    expect(saveDialog()).toBeNull();
    expect(theView()).toBeNull();
  });

  it("SDV-FR-XSVC, SDV-FR-SYSU, SDV-FR-GKMM: a failure keeps the values, and Cancel goes back to the view", async () => {
    handlers.save_surface_document = () => Promise.reject("already_exists");
    fireEvent.click((await mount()).view);
    const read = await within(theView()!).findByRole("region", { name: "Document text" });
    read.scrollTop = 240;
    fireEvent.scroll(read);
    fireEvent.click(screen.getByRole("button", { name: "Save to project" }));
    fireEvent.change(nameField(), { target: { value: "mine.md" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    expect((await screen.findByRole("alert")).textContent).toContain("a file with this name already");
    expect(nameField().value).toBe("mine.md");
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(saveDialog()).toBeNull();
    expect(theView()).not.toBeNull();
    // SDV-FR-GKMM: at the place where the author left it.
    const text = await within(theView()!).findByRole("region", { name: "Document text" });
    await waitFor(() => expect(text.scrollTop).toBe(240));
    expect(onSaved).not.toHaveBeenCalled();
  });

  /** A save on a main branch, up to its confirmation. */
  async function saveOnMain() {
    const guard = { branch: "main", isDefault: true, protection: "unprotected", isMain: true, confirmed: false };
    setBranchWriteGuardReadsForTest(backendReads);
    handlers.get_branch_write_guard = () => guard;
    handlers.confirm_main_branch_write = () => ({ ...guard, confirmed: true });
    await openSave();
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    const confirm = await screen.findByRole("button", { name: /Confirm write/ });
    // SNV-FR-56: one overlay at a time.
    expect(saveDialog()).toBeNull();
    expect(saves()).toHaveLength(0);
    return confirm;
  }
  const saves = () => invokeMock.mock.calls.filter(([cmd]) => cmd === "save_surface_document");

  it("SDV-FR-ORCD: a save that the author confirms opens the file", async () => {
    handlers.save_surface_document = () => NODE;
    fireEvent.click(await saveOnMain());
    await waitFor(() => expect(onSaved).toHaveBeenCalledWith(NODE));
    expect(saveDialog()).toBeNull();
  });

  it("SDV-FR-XSVC: a failure after the confirmation brings the dialog back", async () => {
    handlers.save_surface_document = () => Promise.reject("already_exists");
    fireEvent.click(await saveOnMain());
    expect((await screen.findByRole("alert")).textContent).toContain("a file with this name already");
    expect(nameField().value).toBe("coverage.md");
  });

  it("SDV-FR-XSVC: a cancel of the confirmation writes nothing and leaves the dialog closed", async () => {
    await saveOnMain();
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByRole("button", { name: /Confirm write/ })).toBeNull());
    expect(saves()).toHaveLength(0);
    expect(saveDialog()).toBeNull();
    expect(theView()).toBeNull();
  });

  it.each([
    ["fails", (end: { reject: (e: unknown) => void }) => end.reject("already_exists")],
    ["succeeds", (end: { resolve: (n: TreeNode) => void }) => end.resolve(NODE)],
  ])(
    "SDV-FR-ORCD, SNV-FR-56: a save that %s after the window moved on opens nothing, and one press saves once",
    async (_name, settle) => {
      let end!: { resolve: (n: TreeNode) => void; reject: (e: unknown) => void };
      const pending = new Promise<TreeNode>((resolve, reject) => (end = { resolve, reject }));
      handlers.save_surface_document = () => pending;
      await openSave();
      fireEvent.keyDown(nameField(), { key: "Enter" });
      fireEvent.keyDown(nameField(), { key: "Enter" });
      await waitFor(() => expect(saves()).toHaveLength(1));
      act(() => closeSurfaceDocument("window"));
      await act(async () => {
        settle(end);
        await pending.catch(() => {});
      });
      expect(saves()).toHaveLength(1);
      expect(saveDialog()).toBeNull();
      expect(onSaved).not.toHaveBeenCalled();
    },
  );

  it("SDV-FR-LKEN: no record holds a title, a name, a location, or a text", async () => {
    handlers.save_surface_document = () => Promise.reject("already_exists");
    await openSave();
    fireEvent.change(nameField(), { target: { value: "secret-name.md" } });
    fireEvent.change(screen.getByLabelText("Location"), { target: { value: "docs" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await screen.findByRole("alert");
    flushLogs();
    const records = JSON.stringify(
      invokeMock.mock.calls.filter(([cmd]) => cmd === "append_log_records").map(([, args]) => args),
    );
    expect(records).toContain("document view opened");
    expect(records).toContain("already_exists");
    expect(records).not.toMatch(/secret-name|Coverage|"docs"/);
  });
});

describe("Export", () => {
  it.each([
    ["cancel", true],
    ["done", true],
    ["other-overlay", false],
    ["window", false],
  ] as const)("SDV-FR-SBAF, SNV-FR-56: a dialog that closes by %s opens the view again: %s", async (reason, again) => {
    fireEvent.click((await mount()).view);
    fireEvent.click(screen.getByRole("button", { name: "Export…" }));
    await screen.findByTestId("export-dialog-file");
    act(() => closeExportDialog(reason));
    expect(theView() !== null).toBe(again);
  });

  it("SDV-FR-SBAF: a view that the author closes while the dialog gets its defaults opens no dialog", async () => {
    let answer!: (preference: null) => void;
    const asked = new Promise<null>((resolve) => (answer = resolve));
    handlers.load_export_preference = () => asked;
    fireEvent.click((await mount()).view);
    fireEvent.click(screen.getByRole("button", { name: "Export…" }));
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    await act(async () => {
      answer(null);
      await asked;
    });
    expect(screen.queryByTestId("export-dialog-file")).toBeNull();
    expect(theView()).toBeNull();
  });

  it("SDV-FR-SBAF, EXD-FR-ANGI, SDV-FR-GKMM: exports the document and goes back to the view in its mode", async () => {
    handlers.list_export_calm_sources = () => [];
    handlers.browse_for_save_path = () => ({ selected: { path: "/out/coverage.pdf" } });
    handlers.check_export_destination = () => false;
    handlers.export_document = () => ({ destination: "/out/coverage.pdf", warnings: [] });
    handlers.save_export_preference = () => undefined;
    fireEvent.click((await mount()).view);
    fireEvent.click(within(theView()!).getByRole("button", { name: /source|markdown/i }));
    await waitFor(() => expect(theView()!.querySelector("textarea")).not.toBeNull());
    fireEvent.click(screen.getByRole("button", { name: "Export…" }));
    expect((await screen.findByTestId("export-dialog-file")).textContent).toBe("coverage.md");
    expect(theView()).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Choose…" }));
    await waitFor(() => expect(screen.getByTestId("export-destination").textContent).toBe("/out/coverage.pdf"));
    fireEvent.click(screen.getByRole("button", { name: "Export" }));
    await waitFor(() => expect(theView()).not.toBeNull());
    const source = { surfaceId: "s-1", componentId: "root" };
    expect(invokeMock).toHaveBeenCalledWith("export_document", expect.objectContaining({ source }));
    expect(invokeMock).toHaveBeenCalledWith("list_export_calm_sources", { source });
    await waitFor(() =>
      expect(document.activeElement).toBe(theView()!.querySelector("textarea.editor__source")),
    );
  });
});
