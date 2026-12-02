/**
 * DCR-FR-YZFG / NAW-FR-LUYC: the draft preview tab and a draft's past version
 * carry the view Find panel above the read-only reading
 * (`../../../specifications/ui/DCR-draft-change-review.md`,
 * `../../../specifications/ui/NAW-new-artifact.md`). Both render through
 * `DraftVersionReading`.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

import { DraftPreviewView } from ".";
import { DraftVersionReading } from "../DraftVersionReading";
import { TabScrollScope } from "../../hooks/useRememberedScroll";
import { resetNewDraftProposals } from "../../state/newDraftProposals";
import { resetViewFindForTest, toggleViewFind } from "../../state/viewFind";
import { resetLogBufferForTest } from "../../logging";
import { otherCommand } from "../../test/invokeMocks";

const TAB = "preview:p1";
const BODY = "# Relay auth\n\nThe **relay** signs each request. See [relay docs](https://example.com).";

beforeEach(() => {
  resetLogBufferForTest();
  resetNewDraftProposals();
  resetViewFindForTest();
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) =>
    cmd === "load_new_draft_proposal_body" ? Promise.resolve({ body: BODY }) : otherCommand(cmd),
  );
});
afterEach(cleanup);

async function openFind(query: string) {
  act(() => {
    toggleViewFind(TAB);
  });
  const band = await screen.findByTestId("view-find-band");
  await userEvent.type(within(band).getByLabelText("Find"), query);
  return band;
}

describe("DCR-FR-YZFG: the view Find panel of a draft preview tab", () => {
  it("DCR-FR-YZFG, EFR-FR-NGUE: matches the proposed body as rendered, above the reading and outside its zoom region", async () => {
    render(
      <TabScrollScope tabId={TAB}>
        <DraftPreviewView proposalId="p1" label="relay-auth" />
      </TabScrollScope>,
    );
    await screen.findByRole("heading", { name: "Relay auth" });

    const band = await openFind("relay");
    // The heading, the bold word, and the link's text; not the "**" or the URL.
    expect(within(band).getByTestId("find-count")).toHaveTextContent("1/3");
    expect(band.closest(".editor-zoom")).toBeNull();
    expect(
      band.compareDocumentPosition(screen.getByTestId("draft-version-reading")) &
        Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();

    await userEvent.clear(within(band).getByLabelText("Find"));
    await userEvent.type(within(band).getByLabelText("Find"), "**");
    expect(within(band).getByTestId("find-count")).toHaveTextContent("No results");
  });

  it("EFR-FR-DPZH: closing the panel over a rich reading returns focus to the reading", async () => {
    render(
      <TabScrollScope tabId={TAB}>
        <DraftPreviewView proposalId="p1" label="relay-auth" />
      </TabScrollScope>,
    );
    await screen.findByRole("heading", { name: "Relay auth" });
    await openFind("relay");
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByTestId("view-find-band")).not.toBeInTheDocument());
    const reading = screen.getByTestId("draft-version-reading").closest(".draft-reading__tab");
    expect(reading?.contains(document.activeElement)).toBe(true);
  });
});

describe("NAW-FR-LUYC: the view Find panel over a past version", () => {
  it("NAW-FR-LUYC, EFR-FR-NGUE: a raw-Markdown reading is searched in its source text", async () => {
    render(
      <TabScrollScope tabId={TAB}>
        <DraftVersionReading text={BODY} mode="text" label="past version" />
      </TabScrollScope>,
    );
    const band = await openFind("**");
    expect(within(band).getByTestId("find-count")).toHaveTextContent("1/2");

    // EFR-FR-DPZH: Escape returns focus to the source page.
    await userEvent.keyboard("{Escape}");
    expect(screen.getByTestId("draft-version-reading")).toHaveFocus();
  });
});
