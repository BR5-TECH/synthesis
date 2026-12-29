/** The document in the side, and what it leaves for its tab (`DSD-dashboard-side.md`). */
import { cleanup, render } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";

const { editor, invokeMock } = vi.hoisted(() => ({
  editor: vi.fn((_props: { imageHost?: EditorImageHost }) => null),
  invokeMock: vi.fn(async (cmd: string, _args?: unknown) => {
    if (cmd !== "read_document_image") throw new Error(`unexpected ${cmd}`);
    return { mediaType: "image/png", data: "AAAA" };
  }),
}));
vi.mock("../../Editor", () => ({ Editor: editor }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: invokeMock }));

import { artifactReviewKey, useTaskReviewState } from "../../../state/taskDiscussion";
import { EditSessionStore } from "../../../state/editSessions";
import type { EditorImageHost } from "../../hostImages";
import { DocumentView } from "./DocumentView";

afterEach(cleanup);

function InReview({ path }: { path: string }) {
  return <p data-testid="in-review">{useTaskReviewState(artifactReviewKey(path)).focusedHunkId}</p>;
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

it("EDT-FR-OFQM: the images of the file are read with its path", async () => {
  render(
    <DocumentView path="docs/HLD.md" sessions={new EditSessionStore()} agent="Gerald" decidedAt={{ discussionId: "d1" }} onSubject={vi.fn()} />,
  );
  const host = editor.mock.lastCall?.[0].imageHost;
  await expect(host?.resolve("img/a.png")).resolves.toBe("data:image/png;base64,AAAA");
  expect(invokeMock).toHaveBeenCalledWith("read_document_image", { document: "docs/HLD.md", destination: "img/a.png" });
});
