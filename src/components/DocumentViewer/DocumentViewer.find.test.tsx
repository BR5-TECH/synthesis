// DTV-FR-THOH: the Document tab carries the view Find panel over both views
// (`specifications/ui/DTV-document-text-viewer.md`). The backend is mocked at
// `invoke`; jsdom has no highlight API, so the panel's count is what shows the
// matches here (the painting is covered in `ViewFindBand.test.tsx`).
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { resetViewStateForTest } from "../../state/documentViewState";
import { resetViewFindForTest, toggleViewFind } from "../../state/viewFind";
import { TabScrollScope } from "../../hooks/useRememberedScroll";
import { DocumentTextViewer } from ".";
import { ID, documentText, readReturns, resetFixtures } from "./viewerFixtures";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("./viewerFixtures")).invokeMock,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("./viewerFixtures")).listenMock,
}));
vi.mock("../../logging", async () => (await import("./viewerFixtures")).loggingMock);

const TAB = "document:1";

beforeEach(() => {
  resetFixtures();
  resetViewStateForTest();
  resetViewFindForTest();
});
afterEach(cleanup);

const viewer = () => (
  <TabScrollScope tabId={TAB}>
    <DocumentTextViewer documentId={ID} />
  </TabScrollScope>
);

async function openFind(query: string) {
  act(() => {
    toggleViewFind(TAB);
  });
  await userEvent.type(await screen.findByLabelText("Find"), query);
}

describe("DTV-FR-THOH: the view Find panel of a Document tab", () => {
  it("DTV-FR-THOH, EFR-FR-NGUE: matches the rendered text of the rich view, outside the zoom region", async () => {
    readReturns(documentText("# Plan\n\nThe **plan** has a [plan link](https://example.com)."));
    render(viewer());
    await screen.findByRole("heading", { name: "Plan" });

    await openFind("plan");
    // The heading, the bold word, and the link text: the URL is not shown text.
    expect(screen.getByTestId("find-count")).toHaveTextContent("1/3");
    expect(screen.getByTestId("view-find-band").closest(".editor-zoom")).toBeNull();
  });

  it("DTV-FR-THOH, EFR-FR-LJZV: a switch to Source recomputes the matches over the source text", async () => {
    readReturns(documentText("# Plan\n\n[plan link](https://plan.example.com)"));
    render(viewer());
    await screen.findByRole("heading", { name: "Plan" });
    await openFind("plan");
    expect(screen.getByTestId("find-count")).toHaveTextContent("1/2");

    await userEvent.click(screen.getByRole("radio", { name: "Source" }));
    // The source shows the URL too.
    await waitFor(() => expect(screen.getByTestId("find-count")).toHaveTextContent("1/3"));
  });

  it("DTV-FR-THOH: a .txt document, which has no view switch, carries the panel too", async () => {
    readReturns(documentText("alpha\nbeta alpha", "text"));
    render(viewer());
    await screen.findByText(/beta alpha/);
    expect(screen.queryByRole("radiogroup", { name: "View" })).toBeNull();

    await openFind("alpha");
    expect(screen.getByTestId("find-count")).toHaveTextContent("1/2");
  });
});
