// The Document tab reader (`specifications/ui/DTV-document-text-viewer.md`):
// the phases, the Rich and Source toggle, the source view, the read-only
// surface, and the log records. The backend is mocked at `invoke`.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { documentReaderSessions, forgetDocumentSessions } from "../../state/documentReader";
import { DocumentTextViewer } from ".";
import { resetReaderStores } from "./viewerStores";
import {
  ID,
  backend,
  documentText,
  invokeMock,
  logErrorMock,
  logInfoMock,
  logWarnMock,
  readCalls,
  readRejects,
  readReturns,
  resetFixtures,
} from "./viewerFixtures";

vi.mock("mermaid", async () => (await import("../../test/mermaidMock")).mermaidModule);
vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("./viewerFixtures")).invokeMock,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("./viewerFixtures")).listenMock,
}));
vi.mock("../../logging", async () => (await import("./viewerFixtures")).loggingMock);

beforeEach(() => {
  resetFixtures();
  resetReaderStores();
});
afterEach(cleanup);

const viewer = () => <DocumentTextViewer documentId={ID} />;
const richRegion = () => screen.findByRole("region", { name: "Document text" });
const toggle = () => screen.getByTestId("editor-mode-toggle");
const sourceOf = (name = "Markdown source") =>
  screen.getByRole("textbox", { name }) as HTMLTextAreaElement;

describe("DTV-FR-SQNK: loading and failure", () => {
  it("DTV-FR-SQNK, DTV-FR-HQTN: shows Loading document… in text while the read is pending", async () => {
    readReturns(documentText("x"));
    backend.read = () => new Promise(() => {});
    render(viewer());
    const status = await screen.findByRole("status");
    expect(status).toHaveTextContent("Loading document…");
  });

  it("DTV-FR-SQNK, DTV-FR-BPXG: a read failure shows The document could not be read. and logs it without the path", async () => {
    readRejects("io_error: /secret/path/notes.md");
    render(viewer());
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "The document could not be read.",
    );
    expect(screen.queryByTestId("editor-document")).toBeNull();
    expect(screen.queryByTestId("document-discussion")).toBeNull();
    expect(logErrorMock).toHaveBeenCalledTimes(1);
    expect(logErrorMock).toHaveBeenCalledWith(["frontend"], expect.any(String), {
      reason: "read",
    });
    expect(JSON.stringify(logErrorMock.mock.calls)).not.toContain("/secret");
  });

  it("DTV-FR-SQNK: a document of another format than Markdown or text is a failed read", async () => {
    readReturns(documentText("x", "pdf"));
    render(viewer());
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "The document could not be read.",
    );
    expect(logErrorMock).toHaveBeenCalledWith(["frontend"], expect.any(String), { reason: "read" });
  });

  it("EZM-FR-QGOU, EZM-FR-OXBL: the text of a Document tab is in a zoom region, and the toolbar is not", async () => {
    readReturns(documentText("# Hello"));
    render(viewer());
    const region = await richRegion();
    expect(region).toHaveAttribute("data-zoom-scroller");
    expect(region.closest(".editor-zoom")).not.toBeNull();
    expect(toggle().closest(".editor-zoom")).toBeNull();
  });

  it("DTV-FR-UGVG, DTV-FR-SQNK, DTV-FR-THTI, DDS-FR-PCJN: reads once with the document id, sends no write, no artifact, and no proposal command, and shows no proposal", async () => {
    readReturns(documentText("# Hello"));
    render(viewer());
    await screen.findByRole("heading", { name: "Hello" });
    await screen.findByTestId("draft-open-discussion");
    expect(readCalls()).toEqual([["read_document", { id: ID }]]);
    expect(backend.unknown).toEqual([]);
    const sent = invokeMock.mock.calls.map((call) => String(call[0]));
    for (const cmd of sent) {
      expect(cmd).not.toMatch(/save|write|artifact|proposal/);
    }
    expect(screen.queryByTestId("editor-prompt-proposal-indication")).toBeNull();
    expect(document.querySelector(".editor__proposal-indication")).toBeNull();
  });
});

describe("DTV-FR-BEQL: unavailable", () => {
  it.each(["unavailable", "unknown_document"])(
    "DTV-FR-BEQL, DTV-FR-BPXG: a read that fails as %s shows the unavailable state and logs a warning",
    async (code) => {
      readRejects(code);
      render(viewer());
      expect(await screen.findByText("This document is unavailable.")).toBeInTheDocument();
      expect(screen.getByText(/may have been moved, deleted/)).toBeInTheDocument();
      expect(screen.queryByTestId("editor-document")).toBeNull();
      expect(screen.queryByTestId("document-discussion")).toBeNull();
      expect(logWarnMock).toHaveBeenCalledWith(["frontend"], expect.any(String), {
        reason: "unavailable",
      });
    },
  );
});

describe("DTV-FR-VZNE: the Rich and Source toggle", () => {
  it("DTV-FR-VZNE, DTV-FR-SSQI: a Markdown document opens in the rich view, and the toggle offers the source", async () => {
    readReturns(documentText("# Title\n\nSome *text*."));
    render(viewer());
    const region = await richRegion();
    expect(await screen.findByRole("heading", { name: "Title" })).toBeInTheDocument();
    expect(region.querySelector("em")).toHaveTextContent("text");
    expect(toggle()).toHaveAccessibleName("Show as Markdown source");
    expect(toggle()).toHaveAttribute("data-active", "false");
  });

  it("DTV-FR-VZNE, DTV-FR-CIWP: the toggle shows the exact stored text, and the toggle back shows the rich view", async () => {
    const text = "# Title\n\n  indented  line\n\n- a\n- b\n";
    readReturns(documentText(text));
    const user = userEvent.setup();
    render(viewer());
    await screen.findByRole("heading", { name: "Title" });

    await user.click(toggle());
    expect(sourceOf().value).toBe(text);
    expect(toggle()).toHaveAccessibleName("Show as rich text");
    expect(toggle()).toHaveAttribute("data-active", "true");

    await user.click(toggle());
    expect(await screen.findByRole("heading", { name: "Title" })).toBeVisible();
    expect(toggle()).toHaveAccessibleName("Show as Markdown source");
  });

  it("DTV-FR-VZNE, DTV-FR-HQTN: the Tab key reaches the toggle and the text region, and Enter operates the toggle", async () => {
    readReturns(documentText("# Title"));
    const user = userEvent.setup();
    render(viewer());
    await screen.findByRole("heading", { name: "Title" });
    const region = await richRegion();
    const reached = new Set<Element>();
    for (let i = 0; i < 12 && !(reached.has(toggle()) && reached.has(region)); i++) {
      await user.tab();
      if (document.activeElement) reached.add(document.activeElement);
    }
    expect(reached.has(region)).toBe(true);
    expect(reached.has(toggle())).toBe(true);
    act(() => toggle().focus());
    await user.keyboard("{Enter}");
    expect(sourceOf().value).toBe("# Title");
  });
});

describe("DTV-FR-CIWP: the source view", () => {
  it("DTV-FR-CIWP: a text document opens in the source view with the exact text and no toggle", async () => {
    const text = "line one\n   two  spaces\n\n\tTab\n";
    readReturns(documentText(text, "text"));
    render(viewer());
    const source = await screen.findByRole("textbox", { name: "Source" });
    expect((source as HTMLTextAreaElement).value).toBe(text);
    expect(screen.queryByTestId("editor-mode-toggle")).toBeNull();
    expect(source).toHaveClass("editor__source");
  });
});

describe("DTV-FR-THTI: the reader changes nothing", () => {
  it("DTV-FR-THTI: no formatting toolbar, no Save, and the rich surface takes no input", async () => {
    readReturns(documentText("# Title\n\nBody."));
    render(viewer());
    const region = await richRegion();
    await screen.findByRole("heading", { name: "Title" });
    expect(screen.queryByRole("button", { name: /^Bold/ })).toBeNull();
    expect(screen.queryByRole("button", { name: /^Insert diagram/ })).toBeNull();
    expect(screen.queryByRole("button", { name: /save/i })).toBeNull();
    expect(region.querySelector("[contenteditable='true']")).toBeNull();
    expect(region.querySelector(".ProseMirror")).toHaveAttribute("contenteditable", "false");
  });

  it("DTV-FR-THTI: the source can be selected but not changed", async () => {
    readReturns(documentText("abc", "text"));
    render(viewer());
    const source = (await screen.findByRole("textbox", { name: "Source" })) as HTMLTextAreaElement;
    expect(source).not.toBeDisabled();
    expect(source).toHaveAttribute("readonly");
    act(() => {
      source.focus();
      source.setSelectionRange(0, 2);
    });
    expect(source.selectionEnd - source.selectionStart).toBe(2);
    // A change event, as an input method or an automation sends, applies nothing.
    fireEvent.change(source, { target: { value: "zzz" } });
    const session = documentReaderSessions.get(`${ID}.txt`);
    expect(session?.buffer).toBe("abc");
    expect(session?.dirty).toBe(false);
    expect(source.value).toBe("abc");
    expect(backend.unknown).toEqual([]);
  });

  it("DTV-FR-THTI, DTV-FR-HQTN: Tab in the source moves the focus and inserts nothing", async () => {
    readReturns(documentText("abc", "text"));
    const user = userEvent.setup();
    render(viewer());
    const source = (await screen.findByRole("textbox", { name: "Source" })) as HTMLTextAreaElement;
    act(() => source.focus());
    await user.tab();
    expect(source).not.toHaveFocus();
    expect(source.value).toBe("abc");
  });

  it("DTV-FR-THTI: the frontmatter region applies no change", async () => {
    readReturns(documentText("---\ntitle: x\n---\n# Body\n"));
    render(viewer());
    await screen.findByRole("heading", { name: "Body" });
    fireEvent.change(screen.getByRole("textbox", { name: "Frontmatter" }), {
      target: { value: "title: changed" },
    });
    const session = documentReaderSessions.get(`${ID}.md`);
    expect(session?.buffer).toBe("---\ntitle: x\n---\n# Body\n");
    expect(session?.dirty).toBe(false);
  });
});

describe("DTV-FR-HQTN: keyboard and names", () => {
  it("DTV-FR-HQTN: the rich text region is a named focus stop", async () => {
    readReturns(documentText("# Title"));
    render(viewer());
    const region = await richRegion();
    expect(region).toHaveAttribute("tabindex", "0");
    act(() => region.focus());
    expect(region).toHaveFocus();
  });

  it("DTV-FR-HQTN: every button of the reader has an accessible name", async () => {
    readReturns(documentText("# Title\n\nBody."));
    render(viewer());
    await screen.findByRole("heading", { name: "Title" });
    await screen.findByTestId("draft-open-discussion");
    for (const button of screen.getAllByRole("button")) {
      expect(button).toHaveAccessibleName();
    }
  });
});

describe("DTV-FR-BPXG: logging", () => {
  it("DTV-FR-BPXG: an INFO record carries the format and the UTF-8 byte length and no text", async () => {
    const text = "Secret héllo wörld";
    readReturns(documentText(text));
    render(viewer());
    await richRegion();
    const loaded = logInfoMock.mock.calls.filter(
      (call) => (call[2] as { format?: string } | undefined)?.format !== undefined,
    );
    expect(loaded).toHaveLength(1);
    const [domains, message, fields] = loaded[0];
    expect(domains).toEqual(["frontend"]);
    expect(fields).toEqual({ format: "markdown", bytes: new TextEncoder().encode(text).length });
    expect(String(message)).not.toContain("Secret");
    const everything = JSON.stringify([
      ...logInfoMock.mock.calls,
      ...logWarnMock.mock.calls,
      ...logErrorMock.mock.calls,
    ]);
    expect(everything).not.toContain("Secret");
    expect(everything).not.toContain("notes.md");
    expect(everything).not.toContain("/refs");
  });
});

describe("DTV-FR-XMRL: the choice belongs to the tab", () => {
  it("DTV-FR-XMRL: the choice survives an unmount and a mount of the same tab, and a new tab starts rich", async () => {
    readReturns(documentText("# Title"));
    const user = userEvent.setup();
    const first = render(viewer());
    await screen.findByRole("heading", { name: "Title" });
    await user.click(toggle());
    first.unmount();

    const second = render(viewer());
    await screen.findByTestId("editor-mode-toggle");
    expect(toggle()).toHaveAttribute("data-active", "true");
    second.unmount();

    // The shell forgets the session of a tab that closes.
    forgetDocumentSessions(new Set());
    render(viewer());
    await screen.findByRole("heading", { name: "Title" });
    expect(toggle()).toHaveAttribute("data-active", "false");
  });

  it("DTV-FR-XMRL: the choice is held only in memory", async () => {
    readReturns(documentText("# Title"));
    const user = userEvent.setup();
    render(viewer());
    await screen.findByRole("heading", { name: "Title" });
    await user.click(toggle());
    expect(localStorage.length).toBe(0);
    expect(sessionStorage.length).toBe(0);
    expect(readCalls()).toHaveLength(1);
  });
});
