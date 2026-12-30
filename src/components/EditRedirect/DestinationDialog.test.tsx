/** The dialog for the accepted edits of an agent (`EDR-edit-redirect.md`). */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { DestinationLine, EditRedirectHost } from ".";
import { resetLogBufferForTest } from "../../logging";
import { resetEditDestinationsForTest } from "../../state/editDestinations";
import { requestDestinationChoice } from "../../state/editRedirectRequests";
import { resetMainBranchWriteForTest } from "../../state/mainBranchWrite";
import { AT_START, NO_REPOSITORY, ON_MAIN, OTHER_TASK, placesOf, STREAM, TASK, WORKTREE } from "../../test/editDestinationFixtures";
import { otherCommand } from "../../test/invokeMocks";
import type { DestinationOption, EditDestinations } from "../../types";

const backend = vi.hoisted(() => ({
  places: null as unknown,
  choose: null as null | ((choice: unknown) => unknown),
  chosen: [] as unknown[],
  other: [] as string[],
}));
vi.mock("@tauri-apps/api/core", () => ({
  invoke: async (cmd: string, args?: { choice: unknown }) => {
    if (cmd === "get_edit_destinations") return backend.places;
    if (cmd === "set_prompt_change_destination") {
      backend.chosen.push(args);
      return backend.choose!(args!.choice);
    }
    if (cmd !== "append_log_records") backend.other.push(cmd);
    return otherCommand(cmd);
  },
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const EDITS = { proposalId: "p1", fileName: "HLD.md", count: 2 };

beforeEach(() => {
  resetLogBufferForTest();
  resetMainBranchWriteForTest();
  resetEditDestinationsForTest();
  backend.places = placesOf(TASK);
  backend.choose = () => placesOf(STREAM);
  backend.chosen.length = 0;
  backend.other.length = 0;
});
afterEach(cleanup);

async function open(places: EditDestinations = placesOf(TASK), then: "use" | "accept" = "use") {
  backend.places = places;
  render(<EditRedirectHost />);
  const answered = vi.fn();
  act(() => void requestDestinationChoice({ ...EDITS, then }).then(answered));
  const dialog = await screen.findByRole("dialog", { name: "Where does this edit go?" });
  await within(dialog).findByRole("radio", { name: /New stream/ });
  return { dialog, answered };
}
const rows = (group: string) => within(screen.getByRole("region", { name: group })).getAllByRole("radio").map((r) => r.closest("label")!.textContent);

describe("the places of an accepted edit", () => {
  it("EDR-FR-VWSD, EDR-FR-SHMJ: each place stands in its group, with what fits, and the present place is selected with the focus", async () => {
    const { dialog } = await open();
    expect(dialog).toHaveTextContent("2 edits in HLD.md. You stay on main.");
    expect(rows("Branch of a task")).toEqual(["Card formfits this editAn agent works on it.", "Receipts"]);
    expect(rows("With a task, when it starts")).toEqual(["Refund APIIt has no branch yet. The edit goes there first."]);
    expect(rows("Stream")).toEqual(["docs-pass"]);
    expect(rows("Another worktree")).toEqual(["hld-updatehld-update"]);
    expect(rows("Other")).toEqual(["New streamA new branch from main.", "main, the active branchA main branch. You confirm the write."]);
    expect(screen.getByRole("radio", { name: /Card form/ })).toBeChecked();
    expect(screen.getByRole("radio", { name: /Card form/ })).toHaveFocus();
  });

  it.each<[string, DestinationOption[], RegExp]>([
    ["the first task that fits", [OTHER_TASK, TASK, ON_MAIN], /Card form/],
    ["a task with no branch that fits", [OTHER_TASK, { ...AT_START, fits: true }, ON_MAIN], /Refund API/],
    ["New stream, where there is no other place,", [ON_MAIN], /New stream/],
  ])("EDR-FR-SHMJ, EDR-FR-VWSD: with no place it selects %s, and an empty group does not show", async (_name, options, selected) => {
    await open(placesOf(null, options));
    expect(screen.getByRole("radio", { name: selected })).toBeChecked();
    expect(screen.queryByRole("region", { name: "Another worktree" })).toBeNull();
  });

  it("EDR-FR-SHMJ, EDR-FR-BNWF: with places and none that fits nothing is selected, the first row has the focus, and the action waits", async () => {
    await open(placesOf(null, [OTHER_TASK, STREAM, ON_MAIN]), "accept");
    expect(screen.queryByRole("radio", { checked: true })).toBeNull();
    expect(screen.getByRole("radio", { name: /Receipts/ })).toHaveFocus();
    expect(screen.getByRole("button", { name: "Accept there" })).toBeDisabled();
    await userEvent.click(screen.getByRole("radio", { name: /New stream/ }));
    expect(screen.getByRole("button", { name: "Accept there" })).toBeEnabled();
  });

  it("EDR-FR-SHMJ: a group with more than 6 rows has a filter, which keeps the selected row", async () => {
    const many = ["Cache", "Search", "Import", "Export", "Audit", "Limits"].map((name): DestinationOption => ({ ...OTHER_TASK, name, destination: { kind: "stream", streamId: name } }));
    await open(placesOf(TASK, [TASK, ...many, STREAM, ON_MAIN]));
    expect(screen.getAllByRole("searchbox")).toHaveLength(1);
    await userEvent.type(screen.getByRole("searchbox", { name: "Filter: Branch of a task" }), "PORT");
    expect(rows("Branch of a task").map((r) => r!.slice(0, 6))).toEqual(["Card f", "Import", "Export"]);
  });

  it.each([
    ["use", "Use it"],
    ["accept", "Accept there"],
  ] as const)("EDR-FR-VCLY, EDR-FR-TJPV: from %s the action reads %s, records the choice, and changes no redirect", async (then, name) => {
    const { answered } = await open(placesOf(TASK), then);
    await userEvent.click(screen.getByRole("radio", { name: /docs-pass/ }));
    await userEvent.click(screen.getByRole("button", { name }));
    await waitFor(() => expect(answered).toHaveBeenCalledWith(STREAM));
    expect(backend.chosen).toEqual([{ proposalId: "p1", choice: STREAM.destination }]);
    expect(backend.other).not.toContain("set_edit_redirect");
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("EDR-FR-VCLY: a new stream has a name, and a refusal keeps the dialog open with its places read again", async () => {
    const { answered } = await open(placesOf(null, [WORKTREE, ON_MAIN]));
    await userEvent.click(screen.getByRole("radio", { name: /New stream/ }));
    const name = screen.getByRole("textbox", { name: "Stream name" });
    await userEvent.clear(name);
    expect(screen.getByRole("button", { name: "Use it" })).toBeDisabled();
    await userEvent.type(name, "hld-notes");
    backend.choose = () => Promise.reject("destination_missing");
    backend.places = placesOf(null, [ON_MAIN]);
    await userEvent.click(screen.getByRole("button", { name: "Use it" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("This place is not there any more. Choose another one.");
    await waitFor(() => expect(screen.queryByRole("region", { name: "Another worktree" })).toBeNull());
    expect(name).toHaveValue("hld-notes");
    // The controls were disabled while the choice was sent.
    expect(screen.getByRole("dialog")).toContainElement(document.activeElement as HTMLElement);
    expect(backend.chosen).toEqual([{ proposalId: "p1", choice: { kind: "new_stream", name: "hld-notes" } }]);
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(answered).toHaveBeenCalledWith(null));
  });
});

describe("the line of a place", () => {
  it("PCR-FR-KDGK, EDR-FR-VCLY: Change… opens the dialog, and the line shows the answer", async () => {
    render(
      <>
        <DestinationLine edits={EDITS} />
        <EditRedirectHost />
      </>,
    );
    expect(await screen.findByTestId("edit-destination")).toHaveTextContent("Goes to the branch of Card form");
    await userEvent.click(screen.getByRole("button", { name: "Change…" }));
    await userEvent.click(await screen.findByRole("radio", { name: /docs-pass/ }));
    await userEvent.click(screen.getByRole("button", { name: "Use it" }));
    await waitFor(() => expect(screen.getByTestId("edit-destination")).toHaveTextContent("Goes to the stream docs-pass"));
  });

  it("PCR-FR-KDGK: with no place it asks for one, and a project with no repository has no line", async () => {
    backend.places = placesOf(null);
    const { unmount } = render(<DestinationLine edits={EDITS} />);
    expect(await screen.findByText("Choose where it goes")).toBeInTheDocument();
    unmount();
    resetEditDestinationsForTest();
    const none = vi.fn(() => placesOf(NO_REPOSITORY, [NO_REPOSITORY]));
    backend.places = { then: undefined, get selected() { return none().selected; }, get options() { return none().options; } };
    render(<DestinationLine edits={EDITS} />);
    // The line read the answer, and draws nothing for it.
    await waitFor(() => expect(none).toHaveBeenCalled());
    expect(screen.queryByTestId("edit-destination")).toBeNull();
  });
});
