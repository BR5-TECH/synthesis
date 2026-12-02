/**
 * DFV-FR-OEJI: the Diff tab carries the view Find panel above the comparison
 * (`../../specifications/ui/DFV-diff-viewer.md`). It matches the text of both
 * revisions as shown, leaves out the line numbers and signs, and offers no
 * replacement. jsdom has no highlight API, so the count is what is asserted.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { DiffView } from "./DiffView";
import { EditSessionStore } from "../state/editSessions";
import { resetDiffModes } from "../state/diffModes";
import { resetAppPreferencesCache } from "../state/appPreferences";
import { resetViewFindForTest, toggleViewFind } from "../state/viewFind";
import { TabScrollScope } from "../hooks/useRememberedScroll";
import { resetLogBufferForTest } from "../logging";
import { findDiffLine, makeWireBackend, revs, target } from "../test/diffViewFixtures";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => {}),
}));

const wireBackend = makeWireBackend(invokeMock);
const TAB = "diff:notes.md";

beforeEach(() => {
  invokeMock.mockReset();
  resetDiffModes();
  resetAppPreferencesCache();
  resetViewFindForTest();
  resetLogBufferForTest();
});
afterEach(cleanup);

function renderDiffInTab(path: string) {
  const sessions = new EditSessionStore();
  render(
    <TabScrollScope tabId={TAB}>
      <DiffView target={target(path)} sessions={sessions} />
    </TabScrollScope>,
  );
  return sessions;
}

async function openFind(query: string) {
  act(() => {
    toggleViewFind(TAB);
  });
  const band = await screen.findByTestId("view-find-band");
  await userEvent.type(within(band).getByLabelText("Find"), query);
  return band;
}

describe("DFV-FR-OEJI: the view Find panel of a Diff tab", () => {
  it("DFV-FR-OEJI, EFR-FR-NGUE: matches the text of both revisions in Source, not the line numbers, with no replacement row", async () => {
    wireBackend({ revisions: revs("alpha one\nb\nc\nd\n", "alpha two\nb\nc\nd\n") });
    renderDiffInTab("src/notes.txt");
    await findDiffLine("alpha two");

    const band = await openFind("alpha");
    // The removed line and the added line.
    expect(within(band).getByTestId("find-count")).toHaveTextContent("1/2");
    expect(within(band).queryByLabelText("Replace with")).not.toBeInTheDocument();

    // Line 2 shows its number in the gutter, which is chrome.
    await userEvent.clear(within(band).getByLabelText("Find"));
    await userEvent.type(within(band).getByLabelText("Find"), "2");
    expect(within(band).getByTestId("find-count")).toHaveTextContent("No results");

    // The hunk header is chrome, not text of a revision.
    await userEvent.clear(within(band).getByLabelText("Find"));
    await userEvent.type(within(band).getByLabelText("Find"), "@@");
    expect(within(band).getByTestId("find-count")).toHaveTextContent("No results");

    // The "−" sign of the removed line is chrome too.
    await userEvent.clear(within(band).getByLabelText("Find"));
    await userEvent.type(within(band).getByLabelText("Find"), "−");
    expect(within(band).getByTestId("find-count")).toHaveTextContent("No results");
  });

  it("DFV-FR-OEJI, EFR-FR-LJZV: matches the rendered text in Rich and recomputes when the rendering changes", async () => {
    wireBackend({ revisions: revs("# Was\n\nplain\n", "# Now\n\nplain\n") });
    renderDiffInTab("notes.md");
    await findDiffLine("# Now");
    const band = await openFind("#");
    const sourceCount = within(band).getByTestId("find-count").textContent;
    expect(sourceCount).toMatch(/\/[1-9]/);

    await userEvent.click(screen.getByRole("radio", { name: "Rich" }));
    await screen.findByRole("heading", { name: "Now" });
    // Rich renders the headings as headings: no "#" is shown text…
    await waitFor(() =>
      expect(within(band).getByTestId("find-count")).toHaveTextContent("No results"),
    );
    // …and the heading text itself is matched.
    await userEvent.clear(within(band).getByLabelText("Find"));
    await userEvent.type(within(band).getByLabelText("Find"), "now");
    await waitFor(() => expect(within(band).getByTestId("find-count")).toHaveTextContent("1/1"));
  });

  it("EFR-FR-DPZH: closing the panel returns focus to the comparison", async () => {
    wireBackend({ revisions: revs("alpha one\nb\n", "alpha two\nb\n") });
    renderDiffInTab("src/notes.txt");
    await findDiffLine("alpha two");
    await openFind("alpha");
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByTestId("view-find-band")).not.toBeInTheDocument();
    const body = document.querySelector(".diff-view__body");
    expect(body?.contains(document.activeElement)).toBe(true);
  });

  it("DFV-FR-OEJI, EFR-FR-LJZV: in the side-by-side and final visualizations the panel matches what each shows", async () => {
    wireBackend({ revisions: revs("alpha one\nb\n", "beta two\nb\n") });
    renderDiffInTab("src/notes.txt");
    await findDiffLine("beta two");
    const band = await openFind("alpha");
    expect(within(band).getByTestId("find-count")).toHaveTextContent("1/1");

    const group = screen.getByRole("radiogroup", { name: "Diff visualization" });
    const option = (name: RegExp) =>
      within(group).getAllByRole("radio").find((r) => name.test(r.getAttribute("aria-label") ?? ""))!;

    // Side by side shows both revisions: the removed line is still there.
    await userEvent.click(option(/side/i));
    await waitFor(() => expect(within(band).getByTestId("find-count")).toHaveTextContent("1/1"));
    // Final shows the outcome alone: the removed line is gone.
    await userEvent.click(option(/final/i));
    await waitFor(() =>
      expect(within(band).getByTestId("find-count")).toHaveTextContent("No results"),
    );
  });
});
