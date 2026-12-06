/**
 * DFV-FR-EQOM: the change ruler of a Diff tab
 * (`../../specifications/ui/DFV-diff-viewer.md`,
 * `../../specifications/ui/CRL-change-ruler.md`).
 *
 * jsdom has no layout, so these tests check which rows the ruler reads and
 * where it stands. The placement arithmetic is `ChangeRuler/measure.test.ts`'s.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { resetDiffModes } from "../state/diffModes";
import { resetAppPreferencesCache } from "../state/appPreferences";
import { resetLogBufferForTest } from "../logging";
import { awaitDiff, makeWireBackend, renderDiff, revs, target } from "../test/diffViewFixtures";

const invokeMock = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => {}),
}));

const wireBackend = makeWireBackend(invokeMock);

beforeEach(() => {
  invokeMock.mockReset();
  resetDiffModes();
  resetAppPreferencesCache();
  resetLogBufferForTest();
});

afterEach(cleanup);

/** Old: a b c d; new: a B c d e — one replaced line and one added line. */
const CHANGED = revs("a\nb\nc\nd\n", "a\nB\nc\nd\ne\n");

const ruler = () => screen.getByTestId("diff-change-ruler");
const body = () => document.querySelector<HTMLElement>(".diff-view__body")!;
const markKinds = () =>
  [...ruler().querySelectorAll<HTMLElement>(".change-ruler__mark")].map((m) => m.dataset.kind);
/** What each changed element of the comparison is, in document order. */
const changes = () =>
  [...body().querySelectorAll<HTMLElement>("[data-change]")].map((el) => el.dataset.change);

async function choose(name: string) {
  await userEvent.click(screen.getByRole("radio", { name }));
}

describe("the change ruler of a Diff tab (DFV-FR-EQOM)", () => {
  it("DFV-FR-EQOM, CRL-FR-AYPU: stands beside the comparison's body, outside it", async () => {
    wireBackend({ revisions: CHANGED });
    renderDiff(target());
    await awaitDiff();
    const frame = ruler().parentElement!;
    expect(frame).toHaveClass("diff-view__frame");
    expect(body().parentElement).toBe(frame);
    expect(body().contains(ruler())).toBe(false);
    expect(body().nextElementSibling).toBe(ruler());
    // CRL-FR-JYVP: the rows came after the first measurement.
    await waitFor(() => expect(ruler()).not.toHaveAttribute("data-empty"));
  });

  it("DFV-FR-EQOM, CRL-FR-CIIN: Unified marks its removed and added lines", async () => {
    wireBackend({ revisions: CHANGED });
    renderDiff(target());
    await awaitDiff();
    expect(changes()).toEqual(["del", "add", "add"]);
    await waitFor(() => expect(new Set(markKinds())).toEqual(new Set(["del", "add"])));
  });

  it("DFV-FR-EQOM, CRL-FR-HNFO: Side-by-side marks each aligned row once, in its one scroller", async () => {
    wireBackend({ revisions: CHANGED });
    renderDiff(target());
    await awaitDiff();
    await choose("Side-by-side");
    await screen.findByTestId("diff-side-by-side");
    const scroller = body().querySelector<HTMLElement>(".diff-sbs__scroll")!;
    const rows = [...scroller.querySelectorAll<HTMLElement>(".diff-sbs__row[data-change]")];
    expect(rows.map((r) => r.dataset.change)).toEqual(["mod", "add"]);
    // The cells inside a row carry no change of their own: a row is one run.
    expect(scroller.querySelectorAll(".diff-sbs__cell[data-change]")).toHaveLength(0);
    // Only a row with both sides is "changed", so this mark proves the ruler
    // reads the side-by-side rows.
    await waitFor(() => expect(markKinds()).toContain("mod"));
    // A click on the ruler scrolls the one scroller, not the body around it.
    const inner = vi.fn();
    const outer = vi.fn();
    Object.assign(scroller, { scrollTo: inner });
    Object.assign(body(), { scrollTo: outer });
    ruler().querySelector<HTMLElement>(".change-ruler__track")!.click();
    expect(inner).toHaveBeenCalledTimes(1);
    expect(outer).not.toHaveBeenCalled();
  });

  it("DFV-FR-EQOM: Final marks the outcome's added lines and a line removed outright", async () => {
    wireBackend({ revisions: revs("a\nb\nc\n", "a\nB\n") });
    renderDiff(target());
    await awaitDiff();
    await choose("Final");
    await screen.findByTestId("diff-final");
    // B replaced b, and c is removed with nothing in its place.
    expect(changes()).toEqual(["add", "del"]);
    await waitFor(() => expect(new Set(markKinds())).toEqual(new Set(["add", "del"])));
  });

  it("DFV-FR-EQOM: Rich marks the blocks a Markdown change adds", async () => {
    wireBackend({
      revisions: revs("# Title\n\nOld paragraph.\n", "# Title\n\nNew paragraph.\n\nMore.\n"),
    });
    renderDiff(target("specs/doc.md"));
    await awaitDiff();
    await choose("Rich");
    await waitFor(() => expect(changes().length).toBeGreaterThan(0));
    expect(changes()).toContain("add");
    await waitFor(() => expect(ruler()).not.toHaveAttribute("data-empty"));
  });

  it("DFV-FR-EQOM, CRL-FR-FAQI: a comparison with no change shows no ruler", async () => {
    wireBackend({ revisions: revs("same\n", "same\n") });
    renderDiff(target());
    await awaitDiff();
    expect(ruler()).toHaveAttribute("data-empty", "true");
    expect(markKinds()).toEqual([]);
  });

  it("DFV-FR-EQOM, CRL-FR-FAQI: Final marks no row of a whole new file, so it shows no ruler; Unified marks every line", async () => {
    wireBackend({ revisions: revs(null, "a\nb\n") });
    renderDiff(target());
    await awaitDiff();
    await waitFor(() => expect(changes()).toEqual(["add", "add"]));
    await choose("Final");
    await screen.findByTestId("diff-final");
    expect(changes()).toEqual([]);
    await waitFor(() => expect(ruler()).toHaveAttribute("data-empty", "true"));
  });

  it("DFV-FR-EQOM, CRL-FR-FAQI: a binary file shows no ruler", async () => {
    wireBackend({ revisions: { old: null, new: null, isBinary: true } });
    renderDiff(target("assets/logo.png"));
    await screen.findByText(/binary/i);
    expect(ruler()).toHaveAttribute("data-empty", "true");
  });
});
