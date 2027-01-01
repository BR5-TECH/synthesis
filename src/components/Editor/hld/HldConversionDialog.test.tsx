/**
 * The dialog that converts a project with HLD feature IDs
 * (`HCD-hld-conversion-dialog.md`).
 */
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invokeMock(...args) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));

import { resetLogBufferForTest } from "../../../logging";
import type { HldConversion } from "../../../types";
import { HldConversionDialog } from "./HldConversionDialog";

const preview = (basis: string, extra: Partial<HldConversion> = {}): HldConversion => ({
  basis,
  ids: [{ id: "FA-1", kind: "feature", path: "docs/HLD.md", title: "Self-service refunds", name: "Self-service refunds" }],
  tickets: [{ itemId: "issue-12", name: "Refunds", before: ["FA-1"], after: ["Self-service refunds"] }],
  specifications: ["specifications/a.md", "specifications/b.md"],
  hldFiles: ["docs/HLD.md"],
  noTicket: [{ id: "FA-3", name: "Export", specifications: [] }],
  unconverted: [{ id: "FA-9", reason: "no_title" }],
  ...extra,
});

const calls = (name: string) => invokeMock.mock.calls.filter((c) => c[0] === name).map((c) => c[1]);
let apply: () => Promise<unknown>;
let basis: number;
const close = vi.fn();
const convert = () => screen.getByRole("button", { name: "Convert" });
const open = async () => {
  render(<HldConversionDialog onClose={close} />);
  await screen.findByRole("list", { name: "HLD IDs" });
};

beforeEach(() => {
  resetLogBufferForTest();
  close.mockClear();
  basis = 0;
  apply = () => Promise.resolve({ tickets: 1, specifications: 2, hldFiles: 1, failures: [{ target: "issue-9", reason: "stale" }], unconverted: [] });
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) => {
    if (cmd === "append_log_records") return Promise.resolve();
    if (cmd === "preview_hld_conversion") return Promise.resolve(preview(`b${(basis += 1)}`));
    if (cmd === "apply_hld_conversion") return apply();
    return Promise.reject(new Error(`unexpected ${cmd}`));
  });
});

afterEach(cleanup);

describe("the HLD conversion dialog", () => {
  it("HCD-FR-PWNX, HCD-FR-MBGE, HCD-FR-DJYS: shows the IDs, the changes, the link lines, and the IDs that stay", async () => {
    await open();
    const dialog = screen.getByRole("dialog", { name: "Convert HLD IDs" });
    expect(dialog).toHaveTextContent("Changes: 1 ticket · 2 specifications · 1 HLD file");
    expect(dialog).toHaveTextContent("#12 Refunds");
    expect(dialog).toHaveTextContent("HLD: FA-1");
    expect(dialog).toHaveTextContent("From the HLD: Self-service refunds");
    expect(screen.getByRole("region", { name: "IDs that stay" })).toHaveTextContent("FA-9 (no title)");

    fireEvent.change(screen.getByLabelText("Kind of FA-1"), { target: { value: "requirement" } });
    await waitFor(() => expect(convert()).toBeEnabled());
    expect(calls("preview_hld_conversion")).toEqual([{ choices: [] }, { choices: [{ id: "FA-1", kind: "requirement" }] }]);
    expect(calls("apply_hld_conversion")).toEqual([]);
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(close).toHaveBeenCalledTimes(1);
  });

  it("HCD-FR-ZVQH, HCD-FR-RNLO, HCD-FR-EAWF: applies once with the cleared parts and shows what was written", async () => {
    await open();
    expect(screen.getByText("A part that you clear shows as a gap")).toBeInTheDocument();
    const box = screen.getByRole("checkbox", { name: /Export/ });
    expect(box).toBeChecked();
    fireEvent.click(box);
    fireEvent.click(convert());
    fireEvent.click(convert());
    expect(screen.getByRole("button", { name: "Cancel" })).toBeDisabled();
    expect(await screen.findByText(/Written: 1 ticket, 2 specifications, 1 HLD file/)).toBeInTheDocument();
    expect(screen.getByRole("region", { name: "Failures" })).toHaveTextContent("issue-9: stale");
    expect(calls("apply_hld_conversion")).toEqual([{ choices: [], rejected: ["FA-3"], basis: "b1" }]);
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(close).toHaveBeenCalledTimes(1);
  });

  it("HCD-FR-EAWF: a project that changed shows the reason and is read again", async () => {
    apply = () => Promise.reject({ code: "conversion_changed", message: "The project changed after the preview." });
    await open();
    fireEvent.click(convert());
    expect(await screen.findByRole("alert")).toHaveTextContent("The project changed after the preview.");
    await waitFor(() => expect(calls("preview_hld_conversion")).toHaveLength(2));
    await waitFor(() => expect(convert()).toBeEnabled());
  });
});
