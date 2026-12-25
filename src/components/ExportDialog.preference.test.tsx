/**
 * The export preference in the Export dialog (`EXD-export-dialog.md`
 * EXD-FR-IVAE, EXD-FR-CHVX, EXD-FR-WSDJ, EXD-FR-ITFS): the format and the
 * folder of the last export of the project.
 *
 * The backend is a strict `invoke` mock with fixed answers.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => {}),
}));

import { ExportDialogHost } from "./ExportDialog";
import { closeExportDialog, openExportDialog, resetExportDialogForTest } from "../state/exportDialog";
import { resetToasts, visibleToasts } from "../state/toasts";
import { resetInvokeOrderForTest, setWindowProjectId } from "../api/invoke";
import { flushLogs, resetLogBufferForTest } from "../logging";
import type { ExportRequest } from "../types";

type Handler = (args: Record<string, unknown>) => unknown;
let handlers: Record<string, Handler> = {};

const PATH = "docs/guide.md";
const PROJECT = "/dev/acme";
const REMEMBERED = { format: "docx", destination: "/Users/me/Reports/guide.docx" };
const OCCUPIED = "A file is already there. Export replaces it.";

beforeEach(() => {
  resetLogBufferForTest();
  resetInvokeOrderForTest();
  resetExportDialogForTest();
  resetToasts();
  setWindowProjectId(PROJECT);
  invokeMock.mockReset();
  handlers = {
    list_export_calm_sources: () => [],
    load_export_preference: () => REMEMBERED,
    save_export_preference: () => undefined,
    check_export_destination: () => false,
    export_document: (args) => ({ destination: args.destination, warnings: [] }),
  };
  invokeMock.mockImplementation(async (cmd: string, args: Record<string, unknown>) => {
    if (cmd === "append_log_records") return undefined;
    const handler = handlers[cmd];
    if (!handler) throw new Error(`unexpected command ${cmd}`);
    return handler(args ?? {});
  });
});

afterEach(() => {
  cleanup();
  resetExportDialogForTest();
  setWindowProjectId(null);
});

async function openDialog(options: Parameters<typeof openExportDialog>[1] = {}) {
  render(<ExportDialogHost />);
  await act(async () => {
    await openExportDialog(PATH, options);
  });
  await screen.findByRole("dialog", { name: "Export document" });
}

const callsOf = (cmd: string) =>
  invokeMock.mock.calls.filter(([name]) => name === cmd).map(([, args]) => args);
const exportButton = () => screen.getByRole("button", { name: "Export" });
const destination = () => screen.getByTestId("export-destination");

describe("the export preference", () => {
  it("EXD-FR-IVAE, EXD-FR-CHVX, EXD-FR-WSDJ: the dialog opens ready with the last format and folder, and a success saves what it used", async () => {
    await openDialog();
    expect(callsOf("load_export_preference")).toEqual([{ projectId: PROJECT, path: PATH }]);
    expect(screen.getByRole("radio", { name: ".docx" })).toBeChecked();
    expect(destination()).toHaveTextContent(REMEMBERED.destination);
    fireEvent.click(screen.getByRole("radio", { name: ".pdf" }));
    fireEvent.click(exportButton());
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(callsOf("browse_for_save_path")).toEqual([]);
    expect(callsOf("save_export_preference")).toEqual([
      { projectId: PROJECT, format: "pdf", destination: "/Users/me/Reports/guide.pdf" },
    ]);
  });

  it.each([
    ["pdf", ".pdf", "/Users/me/Reports/guide.pdf"],
    [undefined, ".docx", REMEMBERED.destination],
  ] as const)(
    "EXD-FR-IVAE, EXD-FR-CHVX: an export request with the format %s opens with %s, in the remembered folder",
    async (format, checked, expected) => {
      const request: ExportRequest = {
        id: "req-1",
        path: PATH,
        format,
        discussionId: "d1",
        target: { kind: "artifact", artifactId: "notes.md" },
        state: "pending",
        createdAt: "2026-11-07T10:00:00Z",
      };
      await openDialog({ request });
      expect(screen.getByRole("radio", { name: checked })).toBeChecked();
      expect(destination()).toHaveTextContent(expected);
    },
  );

  it("EXD-FR-CHVX, EXD-FR-WSDJ, EXD-FR-ITFS, EXD-FR-MRTI: a load, a check, and a save that fail leave the export as it was, and log no path", async () => {
    handlers.load_export_preference = () => Promise.reject("store_failed");
    handlers.check_export_destination = () => Promise.reject("invalid_destination");
    handlers.save_export_preference = () => Promise.reject("store_failed");
    handlers.browse_for_save_path = () => ({ selected: { path: "/Users/me/Desktop/guide.pdf" } });
    await openDialog();
    expect(screen.getByRole("radio", { name: ".pdf" })).toBeChecked();
    expect(destination()).toHaveTextContent("No destination chosen");
    expect(exportButton()).toBeDisabled();
    fireEvent.click(screen.getByRole("button", { name: "Choose…" }));
    await waitFor(() => expect(exportButton()).toBeEnabled());
    fireEvent.click(exportButton());
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => {
      flushLogs();
      const logged = JSON.stringify(callsOf("append_log_records"));
      expect(logged).toContain("export preference did not load");
      expect(logged).toContain("export destination could not be checked");
      expect(logged).toContain("export preference was not saved");
      expect(logged).not.toContain("guide");
      expect(logged).not.toContain("/Users/me");
    });
    expect(screen.queryByText(OCCUPIED)).not.toBeInTheDocument();
    expect(visibleToasts().map((t) => t.title)).toEqual(["Document exported"]);
  });

  it("EXD-FR-CHVX: a load that ends after a later opening or a project change opens nothing", async () => {
    const answers: ((value: unknown) => void)[] = [];
    handlers.load_export_preference = () => new Promise((resolve) => answers.push(resolve));
    render(<ExportDialogHost />);
    const first = openExportDialog(PATH);
    const second = openExportDialog("docs/other.md");
    await waitFor(() => expect(answers).toHaveLength(2));
    await act(async () => {
      answers[1](null);
      expect(await second).toBe(true);
      answers[0](null);
      expect(await first).toBe(false);
    });
    expect(screen.getByTestId("export-dialog-file")).toHaveTextContent("other.md");
    act(() => closeExportDialog("cancel"));

    const third = openExportDialog(PATH);
    await waitFor(() => expect(answers).toHaveLength(3));
    setWindowProjectId("/dev/other");
    await act(async () => {
      answers[2](null);
      expect(await third).toBe(false);
    });
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("EXD-FR-WSDJ: a failed export and a cancel save nothing", async () => {
    handlers.export_document = () => Promise.reject("write_failed");
    await openDialog();
    fireEvent.click(exportButton());
    await screen.findByRole("alert");
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(callsOf("save_export_preference")).toEqual([]);
  });

  it("EXD-FR-WSDJ: an export that ends after the window changed its project saves for the project it started in", async () => {
    let end!: (value: unknown) => void;
    handlers.export_document = () => new Promise((resolve) => (end = resolve));
    await openDialog();
    fireEvent.click(exportButton());
    await waitFor(() => expect(callsOf("export_document")).toHaveLength(1));
    act(() => closeExportDialog("window"));
    setWindowProjectId("/dev/other");
    await act(async () => end({ destination: REMEMBERED.destination, warnings: [] }));
    await waitFor(() =>
      expect(callsOf("save_export_preference")).toEqual([
        { projectId: PROJECT, ...REMEMBERED },
      ]),
    );
  });

  it("EXD-FR-ITFS: a file at the destination is stated, does not disable Export, and is asked again for a new destination", async () => {
    handlers.check_export_destination = (args) => args.destination === REMEMBERED.destination;
    await openDialog();
    expect(await screen.findByText(OCCUPIED)).toBeInTheDocument();
    expect(exportButton()).toBeEnabled();
    expect(exportButton()).toHaveAccessibleDescription(OCCUPIED);
    fireEvent.click(screen.getByRole("radio", { name: ".pdf" }));
    await waitFor(() => expect(screen.queryByText(OCCUPIED)).not.toBeInTheDocument());
    expect(callsOf("check_export_destination")).toEqual([
      { projectId: PROJECT, destination: REMEMBERED.destination },
      { projectId: PROJECT, destination: "/Users/me/Reports/guide.pdf" },
    ]);
  });

  it("EXD-FR-ITFS: a late answer for an earlier destination is not shown", async () => {
    const answers = new Map<unknown, (found: boolean) => void>();
    handlers.check_export_destination = (args) =>
      new Promise((resolve) => answers.set(args.destination, resolve));
    await openDialog();
    fireEvent.click(screen.getByRole("radio", { name: ".pdf" }));
    await waitFor(() => expect(answers.size).toBe(2));
    await act(async () => answers.get("/Users/me/Reports/guide.pdf")!(false));
    await act(async () => answers.get(REMEMBERED.destination)!(true));
    expect(screen.queryByText(OCCUPIED)).not.toBeInTheDocument();
  });
});
