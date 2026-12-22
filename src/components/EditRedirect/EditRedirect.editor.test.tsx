import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";

import { EditRedirectHost } from ".";
import { Editor } from "../Editor";
import { MainBranchWriteHost } from "../MainBranchWrite";
import { EditSessionStore } from "../../state/editSessions";
import { isEditGateReading, resetMainBranchWriteForTest } from "../../state/mainBranchWrite";
import { setEditRedirectForTest } from "../../state/editRedirect";
import { streamDocKey } from "../../state/streamDocKey";
import { mainGuard, scriptedReads } from "../../test/mainBranchWriteFixtures";
import { otherCommand } from "../../test/invokeMocks";
import { resetLogBufferForTest } from "../../logging";

const calls = vi.hoisted(() => [] as Array<[string, unknown]>);
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => {
    calls.push([cmd, args]);
    if (cmd === "load_artifact_contents_by_id") return Promise.resolve({ body: "first\n", checksum: "c1" });
    if (cmd === "list_work_streams") return Promise.resolve([]);
    return otherCommand(cmd);
  },
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

beforeEach(() => {
  calls.length = 0;
  resetLogBufferForTest();
  resetMainBranchWriteForTest();
  scriptedReads(mainGuard());
  setEditRedirectForTest(null);
});
afterEach(cleanup);

describe("the editor and the edit redirect (EDR-FR-JZVG, EDR-FR-PUCS, EDR-FR-DNJO)", () => {
  it("EDR-FR-JZVG, MBW-FR-NKWT: the first change of a file on main shows the choice dialog before the confirmation, and the change is not applied", async () => {
    const sessions = new EditSessionStore();
    render(
      <>
        <Editor artifactId="a.md" artifactName="a.md" sessions={sessions} />
        <EditRedirectHost />
        <MainBranchWriteHost />
      </>,
    );
    await screen.findByLabelText("artifact body");
    fireEvent.click(screen.getByRole("button", { name: "Edit as Markdown source" }));
    const source = screen.getByLabelText("Markdown source") as HTMLTextAreaElement;
    await waitFor(() => expect(isEditGateReading()).toBe(false));
    fireEvent.change(source, { target: { value: "first\nheld\n" } });
    expect(await screen.findByRole("dialog", { name: "Where does this edit go?" })).toBeInTheDocument();
    expect(screen.queryByTestId("main-branch-write-dialog")).toBeNull();
    expect(source.value).toBe("first\n");
  });

  it("EDR-FR-PUCS, EDR-FR-DNJO: a tab of a stream loads the file from the stream, and a change asks nothing", async () => {
    const sessions = new EditSessionStore();
    render(
      <>
        <Editor artifactId={streamDocKey("s1", "a.md")} artifactName="a.md" sessions={sessions} />
        <EditRedirectHost />
        <MainBranchWriteHost />
      </>,
    );
    await screen.findByLabelText("artifact body");
    expect(calls).toContainEqual(["load_artifact_contents_by_id", { id: "a.md", streamId: "s1" }]);
    fireEvent.click(screen.getByRole("button", { name: "Edit as Markdown source" }));
    const source = screen.getByLabelText("Markdown source") as HTMLTextAreaElement;
    fireEvent.change(source, { target: { value: "first\nmore\n" } });
    expect(source.value).toBe("first\nmore\n");
    expect(screen.queryByRole("dialog")).toBeNull();
  });
});
