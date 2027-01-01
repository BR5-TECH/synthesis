/**
 * The page view in the Editor tab (`PGV-page-view.md`). The layout of the pages
 * is tested in `pageView/`; here the Editor turns it on and off.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";

import { Editor } from "./Editor";
import { APP_PREFERENCES_CHANGED } from "../events";
import { EditSessionStore } from "../state/editSessions";
import { resetAppPreferencesCache } from "../state/appPreferences";
import { resetEditorZoomForTest, setEditorZoom } from "../state/editorZoom";
import { choosePageView, pageViewChosen, resetPageViewsForTest } from "../state/pageView";
import { notePromptProposalChanged, resetPromptProposals } from "../state/promptProposals";
import { resetProposalHunks } from "../state/proposalHunks";
import { proposal as proposalFixture } from "../test/promptProposalFixtures";
import type { PromptChangeProposal } from "../types";
import { resetLogBufferForTest } from "../logging";

const invokeMock = vi.fn();
let listeners: Record<string, () => void> = {};
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (event: string, callback: () => void) => {
    listeners[event] = callback;
    return () => delete listeners[event];
  }),
  emit: vi.fn(async () => {}),
}));

const BODY = "# Guide\n\n*  First item\n";
const HUNK = {
  id: "h1",
  kind: "replace",
  revision: 0,
  before: "First item",
  after: "First entry",
  anchor: { lead: "*  ", trail: "", hint_start: 12, hint_end: 22 },
};

function proposalIn(state: "pending" | "rejected"): PromptChangeProposal {
  const counts = { pending: 0, accepted: 0, rejected: 0, discussing: 0, withdrawn: 0, [state]: 1 };
  return proposalFixture({
    id: "prop-1",
    artifactId: "a.md",
    path: "a.md",
    state,
    hunkCount: 1,
    counts,
    ledger: [{ id: "h1", kind: "replace", state, edited: false, revision: 0 }],
  });
}
let margins: Record<string, number> | undefined;
let proposals: PromptChangeProposal[];
let body: string;

beforeEach(() => {
  resetLogBufferForTest();
  resetPageViewsForTest();
  resetAppPreferencesCache();
  resetEditorZoomForTest();
  listeners = {};
  margins = undefined;
  proposals = [];
  body = BODY;
  resetPromptProposals();
  resetProposalHunks();
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) => {
    if (cmd === "append_log_records" || cmd === "save_app_preferences") return Promise.resolve();
    if (cmd === "load_artifact_contents_by_id")
      return Promise.resolve({ body, checksum: "ck1" });
    if (cmd === "load_app_preferences") return Promise.resolve({ docxMarginsMm: margins });
    if (cmd === "list_prompt_change_proposals") return Promise.resolve(proposals);
    if (cmd === "load_prompt_change_proposal_hunks")
      return Promise.resolve({ hunks: [HUNK], resolutions: [], checksum: "hk-1", legacy: false });
    if (cmd.startsWith("list_")) return Promise.resolve([]);
    return Promise.reject(new Error(`unexpected command ${cmd}`));
  });
});
afterEach(() => {
  cleanup();
  resetEditorZoomForTest();
});

async function mount(artifactId = "a.md", pages = true) {
  const sessions = new EditSessionStore();
  render(
    <Editor
      artifactId={artifactId}
      artifactName={artifactId}
      sessions={sessions}
      showComments={false}
      showActions={false}
      pages={pages}
    />,
  );
  await screen.findByLabelText(artifactId.endsWith(".md") ? "artifact body" : "Source");
  return sessions;
}

const region = () => screen.getByTestId("editor-zoom-region");
const numbers = () =>
  [...document.querySelectorAll<HTMLElement>("[data-page]")].map((el) => el.dataset.page);
const widthOf = (name: string) => parseFloat(region().style.getPropertyValue(name));

describe("the page view in the Editor tab", () => {
  it("PGV-FR-JYLC, PGV-FR-NOMS, PGV-FR-OCTJ, PGV-FR-VHEG: the toggle shows pages and changes no byte", async () => {
    const sessions = await mount();
    const toggle = screen.getByRole("button", { name: "Show pages", pressed: false });
    expect(screen.getByTestId("editor-mode-toggle").nextElementSibling).toBe(toggle);
    fireEvent.click(toggle);

    expect(screen.getByRole("button", { name: "Hide pages", pressed: true })).toBe(toggle);
    expect(region()).toHaveAttribute("data-page-view", "on");
    expect(numbers()).toEqual(["1 of 1"]);
    expect(screen.queryByTestId("page-width-ruler")).toBeNull();
    const session = sessions.get("a.md")!;
    expect(session.buffer).toBe(BODY);
    expect(session.dirty).toBe(false);

    fireEvent.click(toggle);
    expect(region()).not.toHaveAttribute("data-page-view");
    expect(numbers()).toEqual([]);
    expect(region().style.getPropertyValue("--pv-width")).toBe("");
    expect(screen.getByTestId("page-width-ruler")).toBeInTheDocument();
    expect(session.buffer).toBe(BODY);
  });

  it("PGV-FR-DNAV: raw text disables the toggle with its reason, and rich text shows the pages again", async () => {
    choosePageView("a.md", true);
    await mount();
    fireEvent.click(screen.getByTestId("editor-mode-toggle"));
    const toggle = await screen.findByRole("button", { name: "Hide pages" });
    expect(toggle).toBeDisabled();
    expect(toggle).toHaveAccessibleDescription("Pages show in rich text only.");
    expect(region()).not.toHaveAttribute("data-page-view");
    expect(screen.getByTestId("page-width-ruler")).toBeInTheDocument();
    fireEvent.click(screen.getByTestId("editor-mode-toggle"));
    expect(region()).toHaveAttribute("data-page-view", "on");
    expect(numbers()).toEqual(["1 of 1"]);
  });

  it.each([
    ["a source file", "src/main.rs", true],
    ["a host that is not an Editor tab", "a.md", false],
  ])("PGV-FR-RMHU, PGV-FR-JYLC: %s has no page view", async (_name, id, pages) => {
    choosePageView(id, true);
    await mount(id, pages);
    expect(screen.queryByTestId("editor-page-view-toggle")).toBeNull();
    expect(region()).not.toHaveAttribute("data-page-view");
  });

  it("PGV-FR-MSBX: the frontmatter stands above the first page", async () => {
    body = `---\ntitle: Guide\n---\n${BODY}`;
    choosePageView("a.md", true);
    await mount();
    const frontmatter = await screen.findByLabelText("Frontmatter");
    const page = document.querySelector(".editor__prose")!;
    expect(page.contains(frontmatter)).toBe(false);
    expect(page.compareDocumentPosition(frontmatter)).toBe(Node.DOCUMENT_POSITION_PRECEDING);
  });

  it("PGV-FR-WQTB: the choice of one file leaves another file as it is", async () => {
    await mount("a.md");
    fireEvent.click(screen.getByTestId("editor-page-view-toggle"));
    expect(pageViewChosen("a.md")).toBe(true);
    cleanup();
    await mount("b.md");
    expect(screen.getByRole("button", { name: "Show pages" })).toBeEnabled();
  });

  it("PGV-FR-KXSD, PGV-FR-ZLDR: the page follows the margins of Settings and the zoom level", async () => {
    choosePageView("a.md", true);
    await mount();
    const left = widthOf("--pv-left");
    const width = widthOf("--pv-width");
    margins = { top: 10, bottom: 10, left: 15, right: 15 };
    await waitFor(() => expect(listeners[APP_PREFERENCES_CHANGED]).toBeDefined());
    act(() => listeners[APP_PREFERENCES_CHANGED]());
    await waitFor(() => expect(widthOf("--pv-left")).toBeCloseTo(left / 2, 1));
    expect(widthOf("--pv-width")).toBeCloseTo(width, 1);
    act(() => setEditorZoom(200));
    expect(widthOf("--pv-width")).toBeCloseTo(width * 2, 1);
    expect(widthOf("--pv-left")).toBeCloseTo(left, 1);
  });

  it("PGV-FR-FWLQ: the pages wait while a proposal is pending, and come back after it", async () => {
    choosePageView("a.md", true);
    proposals = [proposalIn("pending")];
    await mount();
    await screen.findByRole("region", { name: "Proposed edits" });
    const toggle = screen.getByRole("button", { name: "Hide pages" });
    expect(toggle).toBeDisabled();
    expect(toggle).toHaveAccessibleDescription(
      "A proposed change is under review. Decide it to use pages.",
    );
    expect(region()).not.toHaveAttribute("data-page-view");
    proposals = [proposalIn("rejected")];
    act(() => notePromptProposalChanged({ artifactId: "a.md", proposal: proposals[0] }));
    await waitFor(() => expect(region()).toHaveAttribute("data-page-view", "on"));
    expect(toggle).toBeEnabled();
  });
});
