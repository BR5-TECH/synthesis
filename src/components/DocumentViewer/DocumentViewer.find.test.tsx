// DTV-FR-THOH: the Document tab carries the Editor's Find panel in its
// read-only form (`specifications/ui/DTV-document-text-viewer.md`,
// `EFR-editor-find-replace.md` EFR-FR-VSHV). The shell's routing of ⌘F is
// covered in `saveActions.find.test.ts`; here the store change that the shell
// makes drives the reader directly.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";

import { documentReaderSessions } from "../../state/documentReader";
import { DocumentTextViewer } from ".";
import { ID, documentText, readReturns, resetFixtures } from "./viewerFixtures";
import { resetReaderStores } from "./viewerStores";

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

const MD_KEY = `${ID}.md`;
const TXT_KEY = `${ID}.txt`;

describe("DTV-FR-THOH: the Find panel of a Document tab", () => {
  it("DTV-FR-THOH, EFR-FR-VSHV, EFR-FR-SROU: Find opens over the rich view and counts its matches", async () => {
    readReturns(documentText("# Plan\n\nThe **plan** has a [plan link](https://example.com)."));
    render(<DocumentTextViewer documentId={ID} />);
    await screen.findByRole("heading", { name: "Plan" });

    act(() => documentReaderSessions.setFind(MD_KEY, { form: "find", query: "plan" }));
    expect(await screen.findByTestId("find-panel")).toHaveAttribute("data-form", "find");
    // EFR-FR-SROU: the reader carries the Editor's Find, not the view Find panel.
    expect(screen.queryByTestId("view-find-band")).toBeNull();
    // The heading, the bold word, and the link text: the URL is not shown text.
    expect(screen.getByTestId("find-count")).toHaveTextContent("1/3");
  });

  it("DTV-FR-THOH, EFR-FR-VSHV: a toggle to the source counts the matches of the source text", async () => {
    readReturns(documentText("# Plan\n\n[plan link](https://plan.example.com)"));
    render(<DocumentTextViewer documentId={ID} />);
    await screen.findByRole("heading", { name: "Plan" });
    act(() => documentReaderSessions.setFind(MD_KEY, { form: "find", query: "plan" }));
    await waitFor(() => expect(screen.getByTestId("find-count")).toHaveTextContent("1/2"));

    fireEvent.click(screen.getByTestId("editor-mode-toggle"));
    await waitFor(() => expect(screen.getByTestId("find-count")).toHaveTextContent("1/3"));
  });

  it("DTV-FR-THOH, EFR-FR-VSHV: a Find & Replace form shows as Find, and Enter changes no text", async () => {
    const text = "alpha\nbeta alpha";
    readReturns(documentText(text, "text"));
    render(<DocumentTextViewer documentId={ID} />);
    await screen.findByRole("textbox", { name: "Source" });

    act(() =>
      documentReaderSessions.setFind(TXT_KEY, { form: "replace", query: "alpha", replacement: "x" }),
    );
    expect(await screen.findByTestId("find-panel")).toHaveAttribute("data-form", "find");
    expect(screen.queryByLabelText("Replace with")).toBeNull();
    expect(screen.queryByRole("button", { name: "Replace All" })).toBeNull();
    expect(screen.getByTestId("find-count")).toHaveTextContent("1/2");
    fireEvent.keyDown(screen.getByLabelText("Find"), { key: "Enter" });
    expect(screen.getByTestId("find-count")).toHaveTextContent("2/2");
    expect(documentReaderSessions.get(TXT_KEY)?.buffer).toBe(text);
    expect(documentReaderSessions.get(TXT_KEY)?.dirty).toBe(false);
  });
});
