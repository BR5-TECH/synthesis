/** All features in the side (`AFT-all-features.md`). */
import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import type { LineFeature, MarkKind, ProjectLineModel } from "../line/projectLineModel";
import { AllFeatures } from "./AllFeatures";

afterEach(cleanup);

const feature = (name: string, tone: MarkKind): LineFeature => ({
  id: name,
  kind: "feature",
  name,
  marks: [{ id: `t-${name}`, itemId: null, name, kind: tone, next: "" }],
  merged: tone === "merged" ? 1 : 0,
  words: tone === "merged" ? "merged" : "runs",
  tone,
  outside: false,
  gap: null,
  coverageOld: false,
});
const open = Array.from({ length: 23 }, (_, n) => feature(`Open ${n + 1}`, "agent"));
const model: ProjectLineModel = {
  empty: false,
  hld: { files: [], features: 0, unplanned: 0, changed: 0 },
  done: [],
  milestones: [
    { id: "m1", name: "Beta", due: "2027-03-31", release: null, current: true, merged: 1, total: 24, features: [...open, feature("Ledger", "merged")] },
    { id: "m2", name: "GA", due: null, release: null, current: false, merged: 0, total: 1, features: [feature("Vault", "agent")] },
  ],
  loose: [],
};

describe("all features", () => {
  it("AFT-FR-NQHM, AFT-FR-VBCT, AFT-FR-KRGF, AFT-FR-EOSI, AFT-FR-HMXZ, AFT-FR-CUPL: the current group is open and cut, the merged ones are closed, and a row opens", async () => {
    const onOpen = vi.fn();
    render(<AllFeatures model={model} onOpen={onOpen} />);
    expect(screen.getAllByRole("radio").map((r) => r.textContent)).toEqual(["Open 24", "Needs you 0", "Running 24", "All 25"]);
    expect(screen.getByRole("radio", { name: "Open 24" })).toBeChecked();
    const beta = screen.getByRole("region", { name: "Beta" });
    expect(within(beta).getByRole("button", { name: "Beta 1 of 24 merged · due 31 Mar" })).toHaveAttribute("aria-expanded", "true");
    expect(within(beta).getByRole("button", { name: /^Open 1\s*1 task/ })).toHaveTextContent("runs");
    expect(within(beta).queryByText("Open 21")).toBeNull();
    await userEvent.click(within(beta).getByRole("button", { name: "3 more" }));
    expect(within(beta).getByText("Open 23")).toBeInTheDocument();
    expect(within(beta).getByRole("button", { name: "Show fewer" })).toHaveFocus();
    expect(within(beta).queryByText("Ledger")).toBeNull();
    await userEvent.click(within(beta).getByRole("button", { name: "Merged 1" }));
    expect(within(beta).getByText("Ledger")).toBeInTheDocument();

    await userEvent.click(screen.getByRole("radio", { name: "All 25" }));
    expect(within(beta).queryByRole("button", { name: "Merged 1" })).toBeNull();

    expect(screen.queryByText("Vault")).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: /^GA/ }));
    await userEvent.click(screen.getByRole("button", { name: /^Vault/ }));
    expect(onOpen).toHaveBeenCalledWith({ feature: model.milestones[1].features[0], milestoneId: "m2" });

    // A search opens a group that the author closed.
    await userEvent.click(screen.getByRole("button", { name: /^GA/ }));
    expect(screen.queryByText("Vault")).toBeNull();
    const find = screen.getByRole("searchbox", { name: "Find a feature" });
    await userEvent.type(find, "vault");
    expect(screen.getByRole("button", { name: /^Vault/ })).toBeInTheDocument();
    await userEvent.clear(find);
    await userEvent.type(find, "nothing");
    expect(screen.getByText("No feature has this name.")).toBeInTheDocument();
  });
});
