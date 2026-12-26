/** The document in the side, and what it leaves for its tab (`DSD-dashboard-side.md`). */
import { cleanup, render } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";

vi.mock("../../Editor", () => ({ Editor: () => null }));

import { artifactReviewKey, useDraftReviewState } from "../../../state/draftDiscussion";
import { EditSessionStore } from "../../../state/editSessions";
import { DocumentView } from "./DocumentView";

afterEach(cleanup);

function InReview({ path }: { path: string }) {
  return <p data-testid="in-review">{useDraftReviewState(artifactReviewKey(path)).focusedHunkId}</p>;
}

it("DSD-FR-RKKA: the edit in review stays when the side goes, so the tab opens at it", () => {
  const path = "docs/HLD.md";
  const view = render(
    <DocumentView path={path} hunkId="h4" sessions={new EditSessionStore()} agent="Gerald" decidedAt={{ discussionId: "d1" }} onSubject={vi.fn()} />,
  );
  view.unmount();
  const { getByTestId } = render(<InReview path={path} />);
  expect(getByTestId("in-review")).toHaveTextContent("h4");
});
