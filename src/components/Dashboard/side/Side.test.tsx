/** The frame of the side (`DSD-dashboard-side.md`): what stands in it for each kind of thing. */
import { afterEach, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { useIsEmbedded } from "../../TaskDiscussion/embeddedSurface";
import type { FactoryTabTarget } from "../../../types";

vi.mock("../../Factory/tabs/FactoryTabView", () => ({
  FactoryTabSurface: ({ target }: { target: FactoryTabTarget }) => (
    <p data-testid="tab">{`${target.kind} ${useIsEmbedded() ? "with no discussion column" : ""}`}</p>
  ),
}));

import type { SideThing } from "../../../state/dashboardView";
import { Side } from "./Side";

afterEach(cleanup);

function show(thing: SideThing, onAsk = vi.fn()) {
  render(
    <Side thing={thing} name="Card form" share={0.4} onShare={vi.fn()} canGoBack={false} onBack={vi.fn()} onClose={vi.fn()} agent="Gerald" onAsk={onAsk}>
      <p>The content of the page</p>
    </Side>,
  );
  return onAsk;
}

it.each<[SideThing, string | null]>([
  [{ kind: "feature", itemId: "f1" }, "plan_feature"],
  [{ kind: "change_request", itemId: "t1" }, "change_request"],
  [{ kind: "run", runId: "r1", view: "run" }, "run"],
  [{ kind: "merge", itemId: "t1" }, "merge"],
  [{ kind: "document", path: "a.md" }, null],
  [{ kind: "milestone", itemId: "m1" }, null],
  [{ kind: "waits" }, null],
  [{ kind: "conflicts" }, null],
  [{ kind: "drift", checkId: "dc1" }, null],
])("DSD-FR-CBFB, DSD-FR-YRMU: %o shows the content of its tab with no discussion column, or that of the page", (thing, tab) => {
  show(thing);
  if (tab) expect(screen.getByTestId("tab")).toHaveTextContent(`${tab} with no discussion column`);
  else expect(screen.getByText("The content of the page")).toBeInTheDocument();
});

it("DSD-FR-NELW: a selection of text offers Ask, which gives the text", async () => {
  const onAsk = show({ kind: "milestone", itemId: "m1" });
  const text = screen.getByText("The content of the page");
  window.getSelection()?.selectAllChildren(text);
  fireEvent(document, new Event("selectionchange"));
  await userEvent.click(await screen.findByRole("button", { name: "Ask Gerald" }));
  expect(onAsk).toHaveBeenCalledWith("The content of the page");
  window.getSelection()?.removeAllRanges();
  fireEvent(document, new Event("selectionchange"));
  expect(screen.queryByRole("button", { name: "Ask Gerald" })).toBeNull();
});
