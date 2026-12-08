// The links of the Document tab reader (`DTV-document-text-viewer.md`
// DTV-FR-CRWD, DTV-FR-OSQM, DTV-FR-FOEG, DTV-FR-BPXG): a plain click follows a
// link, by the rules of the Editor for a URL and by the collection for a path.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";

import { LinkOpenerContext, type LinkOpener } from "../linkFollow";
import {
  configureDocumentRoutes,
  requestDocumentFragment,
  takeDocumentFragment,
} from "../../state/documentRoutes";
import { resetToasts, visibleToasts } from "../../state/toasts";
import { DocumentTextViewer } from ".";
import {
  ID,
  backend,
  documentText,
  entry,
  logWarnMock,
  readReturns,
  resetFixtures,
} from "./viewerFixtures";
import { resetReaderStores } from "./viewerStores";
import type { DocumentEntry } from "../../types";

const openUrlMock = vi.fn(async (_url: string) => {});
vi.mock("@tauri-apps/plugin-opener", () => ({
  openUrl: (url: string) => openUrlMock(url),
}));
vi.mock("mermaid", async () => (await import("../../test/mermaidMock")).mermaidModule);
vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("./viewerFixtures")).invokeMock,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("./viewerFixtures")).listenMock,
}));
vi.mock("../../logging", async () => (await import("./viewerFixtures")).loggingMock);

const OTHER = "doc-11111111111111111111111111111111";
const WORKTREE = "doc-22222222222222222222222222222222";
const BODY = [
  "# Intro",
  "",
  "[site](https://example.com/a?token=s3cret) [mail](mailto:a@b.c)",
  "[down](#details) [nowhere](#missing)",
  "[other](./other.md#Setup) [up](../up/c.md) [abs](/refs/other.md)",
  "[tree](tree.md#Top) [stray](./stray.md) [self](notes.md#details) [ftp](ftp://x.y/z)",
  "",
  "## Details",
  "",
  "End.",
  "",
].join("\n");

let scrollIntoView: ReturnType<typeof vi.fn>;
const originalScroll = Object.getOwnPropertyDescriptor(HTMLElement.prototype, "scrollIntoView");
let routes: {
  open: ReturnType<typeof vi.fn<(entry: DocumentEntry) => void>>;
  openById: ReturnType<typeof vi.fn<(documentId: string) => void>>;
};
let opener: LinkOpener;

beforeEach(() => {
  resetFixtures();
  resetReaderStores();
  resetToasts();
  openUrlMock.mockClear();
  scrollIntoView = vi.fn();
  Object.defineProperty(HTMLElement.prototype, "scrollIntoView", {
    configurable: true,
    writable: true,
    value: scrollIntoView,
  });
  routes = { open: vi.fn<(entry: DocumentEntry) => void>(), openById: vi.fn<(documentId: string) => void>() };
  configureDocumentRoutes(routes);
  opener = {
    roots: ["/work/project"],
    openFile: vi.fn(),
    takePendingFragment: vi.fn(() => null),
    activeFileChanged: vi.fn(),
  };
  backend.documents = [
    entry(),
    entry({ id: OTHER, path: "/refs/other.md", name: "other.md" }),
    entry({ id: "doc-33333333333333333333333333333333", path: "/up/c.md", name: "c.md" }),
    entry({
      id: WORKTREE,
      path: "/refs/tree.md",
      name: "tree.md",
      project_path: "docs/tree.md",
    }),
  ];
});
afterEach(() => {
  cleanup();
  if (originalScroll) Object.defineProperty(HTMLElement.prototype, "scrollIntoView", originalScroll);
  else delete (HTMLElement.prototype as unknown as Record<string, unknown>).scrollIntoView;
});

async function mount(withOpener = true) {
  readReturns(documentText(BODY));
  const viewer = <DocumentTextViewer documentId={ID} />;
  render(
    withOpener ? (
      <LinkOpenerContext.Provider value={opener}>{viewer}</LinkOpenerContext.Provider>
    ) : (
      viewer
    ),
  );
  await screen.findByRole("heading", { name: "Intro" });
}

const click = (text: string) => {
  const link = Array.from(document.querySelectorAll(".ProseMirror a")).find(
    (a) => a.textContent === text,
  );
  if (!link) throw new Error(`no link ${text}`);
  fireEvent.click(link, { button: 0 });
};

describe("DTV-FR-CRWD: a plain click follows a link", () => {
  it("DTV-FR-CRWD: an https and a mailto link open outside the app", async () => {
    await mount();
    click("site");
    click("mail");
    await waitFor(() => expect(openUrlMock).toHaveBeenCalledTimes(2));
    expect(openUrlMock.mock.calls.map((c) => c[0])).toEqual([
      "https://example.com/a?token=s3cret",
      "mailto:a@b.c",
    ]);
  });

  it("DTV-FR-CRWD, DTV-FR-FOEG: another scheme is refused and opens nothing", async () => {
    await mount();
    click("ftp");
    await waitFor(() => expect(visibleToasts().length).toBe(1));
    expect(openUrlMock).not.toHaveBeenCalled();
    expect(routes.open).not.toHaveBeenCalled();
    // DTV-FR-BPXG: a WARN record for the refused link, with no destination.
    expect(logWarnMock).toHaveBeenCalledWith(["frontend"], "link refused", {
      reason: "scheme",
      scheme: "ftp",
      rule: "EDT-FR-AWFH",
    });
  });
});

describe("DTV-FR-OSQM: a fragment link", () => {
  it("DTV-FR-OSQM: scrolls to the heading whose anchor matches", async () => {
    await mount();
    click("down");
    await waitFor(() => expect(scrollIntoView).toHaveBeenCalled());
    expect(scrollIntoView.mock.contexts.map((el) => (el as Element).textContent)).toContain("Details");
  });

  it("DTV-FR-OSQM: a fragment that matches no heading scrolls nothing", async () => {
    await mount();
    click("nowhere");
    await waitFor(() => expect(visibleToasts().length).toBe(1));
    expect(scrollIntoView).not.toHaveBeenCalled();
  });

  it("DTV-FR-OSQM, DTV-FR-FOEG: a link to the document itself scrolls and opens no tab", async () => {
    await mount();
    click("self");
    await waitFor(() => expect(scrollIntoView).toHaveBeenCalled());
    expect(routes.open).not.toHaveBeenCalled();
    expect(opener.openFile).not.toHaveBeenCalled();
  });
});

describe("DTV-FR-FOEG: a path link", () => {
  it("DTV-FR-FOEG: a Document tab that opens for a link shows the heading of its fragment, one time", async () => {
    requestDocumentFragment(ID, "details");
    await mount();
    await waitFor(() =>
      expect(scrollIntoView.mock.contexts.map((el) => (el as Element).textContent)).toContain("Details"),
    );
    expect(takeDocumentFragment(ID)).toBeNull();
  });

  it("DTV-FR-FOEG, DTV-FR-BPXG: when the collection cannot be listed, the link is refused and the record names no path", async () => {
    await mount();
    backend.documents = [];
    const { invokeMock } = await import("./viewerFixtures");
    const wired = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation(async (cmd: string, args?: Record<string, unknown>) =>
      cmd === "list_documents" ? Promise.reject("store_unavailable") : wired(cmd, args),
    );
    click("other");
    await waitFor(() => expect(visibleToasts().length).toBe(1));
    expect(routes.open).not.toHaveBeenCalled();
    expect(JSON.stringify(logWarnMock.mock.calls)).not.toContain("other.md");
  });

  it("DTV-FR-FOEG: with no project opener, a document of the worktree opens in a Document tab", async () => {
    await mount(false);
    click("tree");
    await waitFor(() => expect(routes.open).toHaveBeenCalledTimes(1));
    expect(routes.open.mock.calls[0][0]).toMatchObject({ id: WORKTREE });
    expect(takeDocumentFragment(WORKTREE)).toBe("Top");
  });

  it("DTV-FR-FOEG: a relative path to a document of the collection opens it at its fragment", async () => {
    await mount();
    click("other");
    await waitFor(() => expect(routes.open).toHaveBeenCalledTimes(1));
    expect(routes.open.mock.calls[0][0]).toMatchObject({ id: OTHER });
    expect(takeDocumentFragment(OTHER)).toBe("Setup");
  });

  it("DTV-FR-FOEG: a path that goes up a folder, and an absolute path, resolve against the collection", async () => {
    await mount();
    click("up");
    await waitFor(() => expect(routes.open).toHaveBeenCalledTimes(1));
    expect(routes.open.mock.calls[0][0]).toMatchObject({ path: "/up/c.md" });
    click("abs");
    await waitFor(() => expect(routes.open).toHaveBeenCalledTimes(2));
    expect(routes.open.mock.calls[1][0]).toMatchObject({ id: OTHER });
    expect(takeDocumentFragment(OTHER)).toBeNull();
  });

  it("DTV-FR-FOEG, TAB-FR-UEKW: a document of the worktree opens in the Editor at its fragment", async () => {
    await mount();
    click("tree");
    await waitFor(() => expect(opener.openFile).toHaveBeenCalledWith("docs/tree.md", "Top"));
    expect(routes.open).not.toHaveBeenCalled();
  });

  it("DTV-FR-FOEG, DTV-FR-BPXG: a path that is no document is refused, and the record names no path", async () => {
    await mount();
    click("stray");
    await waitFor(() => expect(visibleToasts().length).toBe(1));
    expect(routes.open).not.toHaveBeenCalled();
    expect(opener.openFile).not.toHaveBeenCalled();
    expect(logWarnMock).toHaveBeenCalledWith(["frontend"], "link refused", {
      reason: "not-a-document",
      rule: "DTV-FR-FOEG",
    });
  });

  it("DTV-FR-BPXG: no record of a followed link carries its destination", async () => {
    await mount();
    for (const text of ["site", "other", "stray", "ftp", "nowhere"]) click(text);
    // Every path has run: the open, the URL, and the refusal of the stray path,
    // which comes last because it waits for the list of the collection.
    await waitFor(() => expect(routes.open).toHaveBeenCalled());
    await waitFor(() => expect(openUrlMock).toHaveBeenCalled());
    await waitFor(() =>
      expect(logWarnMock).toHaveBeenCalledWith(["frontend"], "link refused", {
        reason: "not-a-document",
        rule: "DTV-FR-FOEG",
      }),
    );
    const logged = JSON.stringify(
      (await import("./viewerFixtures")).loggingMock.logDebug.mock.calls.concat(
        logWarnMock.mock.calls,
      ),
    );
    for (const part of ["s3cret", "example.com", "stray", "other.md", "/refs", "x.y"]) {
      expect(logged).not.toContain(part);
    }
  });
});
