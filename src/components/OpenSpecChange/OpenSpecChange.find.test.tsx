/**
 * OCW-FR-NGRN: the change workspace carries the view Find panel above its
 * reading pane (`../../../specifications/ui/OCW-openspec-change-workspace.md`).
 * jsdom has no highlight API, so the panel's count shows the matches.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => {}),
}));

import { OpenSpecChangeWorkspace } from ".";
import { demoChange } from "./fixtures";
import { TabScrollScope } from "../../hooks/useRememberedScroll";
import { resetLogBufferForTest } from "../../logging";
import { resetViewFindForTest, toggleViewFind } from "../../state/viewFind";
import {
  changeBackend,
  changeTarget,
  resetChangeWorkspaceStores,
  wireChangeBackend,
  type ChangeBackend,
} from "../../test/changeWorkspaceFixtures";

let backend: ChangeBackend;
/** The shared backend's answers, for a test that overrides one command. */
let wired: (cmd: string, args?: Record<string, unknown>) => unknown;
const TAB = "tab-1";

beforeEach(() => {
  resetChangeWorkspaceStores();
  resetViewFindForTest();
  resetLogBufferForTest();
  invokeMock.mockReset();
  backend = changeBackend({ proposals: [], discussions: [] });
  wireChangeBackend(invokeMock, backend);
  const rest = invokeMock.getMockImplementation()!;
  wired = rest;
  invokeMock.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
    if (cmd === "read_openspec_change") return demoChange();
    return rest(cmd, args);
  });
});
afterEach(() => {
  cleanup();
  expect(backend.unknown).toEqual([]);
});

async function draw() {
  render(
    <TabScrollScope tabId={TAB}>
      <OpenSpecChangeWorkspace
        tabId={TAB}
        target={{
          location: { kind: "stream", streamId: "s-1" },
          name: "add-logout-3f2a",
          streamName: "auth-work",
          file: null,
          openSeq: 1,
        }}
        onOpenArtifact={vi.fn()}
      />
    </TabScrollScope>,
  );
  await screen.findByTestId("openspec-reading");
}

async function openFind(query: string) {
  act(() => {
    toggleViewFind(TAB);
  });
  const band = await screen.findByTestId("view-find-band");
  await userEvent.type(within(band).getByLabelText("Find"), query);
  return band;
}

describe("OCW-FR-NGRN: the view Find panel of the change workspace", () => {
  it("OCW-FR-NGRN, EFR-FR-NGUE: matches the reading pane as shown, not the file's controls", async () => {
    await draw();
    const band = await openFind("cannot");
    expect(within(band).getByTestId("find-count")).toHaveTextContent("1/1");
    // The band sits above the reading pane and outside it.
    expect(within(screen.getByTestId("openspec-reading")).queryByTestId("view-find-band")).toBeNull();

    // The Rich and Source buttons of a file are chrome, not its text.
    await userEvent.clear(within(band).getByLabelText("Find"));
    await userEvent.type(within(band).getByLabelText("Find"), "Source");
    expect(within(band).getByTestId("find-count")).toHaveTextContent("No results");
  });

  it("OCW-FR-NGRN, EFR-FR-LJZV: a file switched to Source is searched in its source text", async () => {
    await draw();
    // Rich shows the link's text; Source shows its Markdown.
    const band = await openFind("](");
    expect(within(band).getByTestId("find-count")).toHaveTextContent("No results");

    const group = screen.getByRole("group", { name: "View of proposal.md" });
    await userEvent.click(within(group).getByRole("button", { name: "Source" }));
    // The link and the image.
    await waitFor(() => expect(within(band).getByTestId("find-count")).toHaveTextContent("1/2"));
  });

  it("OCW-FR-NGRN, EFR-FR-LJZV: choosing another artifact recomputes over its files", async () => {
    await draw();
    // The proposal says "log out"; the specs name the requirement "Logout".
    const band = await openFind("logout");
    expect(within(band).getByTestId("find-count")).toHaveTextContent("No results");

    const specs = screen.getAllByTestId("openspec-artifact").find((b) => b.textContent?.startsWith("specs"))!;
    await userEvent.click(specs);
    await waitFor(() =>
      expect(within(band).getByTestId("find-count")).toHaveTextContent(/^1\/\d+$/),
    );
    // The query is kept with the panel (EFR-FR-DTSD).
    expect(within(band).getByLabelText("Find")).toHaveValue("logout");
  });
});

describe("OCW-FR-NGRN: the view Find panel over a shown version", () => {
  beforeEach(() => {
    // The history fixtures read the change from the shared backend.
    invokeMock.mockReset();
    wireChangeBackend(invokeMock, backend);
  });

  it("OCW-FR-NGRN, EFR-FR-LJZV: searches the version as shown, and the comparison once it shows", async () => {
    const user = userEvent.setup();
    render(
      <TabScrollScope tabId={TAB}>
        <OpenSpecChangeWorkspace tabId={TAB} target={changeTarget()} onOpenArtifact={vi.fn()} />
      </TabScrollScope>,
    );
    await screen.findAllByTestId("openspec-artifact");
    await user.click(screen.getByRole("button", { name: "History" }));
    await waitFor(() => expect(screen.getAllByTestId("openspec-version")).toHaveLength(3));
    await user.click(screen.getAllByTestId("openspec-version")[2]);
    await screen.findByTestId("openspec-version-banner");
    await waitFor(() =>
      expect(screen.getByTestId("openspec-reading")).toHaveTextContent("Users cannot leave."),
    );

    const band = await openFind("leave");
    expect(within(band).getByTestId("find-count")).toHaveTextContent("1/1");
    expect(within(band).queryByLabelText("Replace with")).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Compare with current" }));
    await waitFor(() =>
      expect(screen.getByRole("region", { name: "Comparison" })).toBeInTheDocument(),
    );
    await waitFor(() =>
      expect(within(band).getByTestId("find-count")).toHaveTextContent(/^1\/\d+$/),
    );
  });
});

describe("OCW-FR-NGRN: an artifact of more than one file", () => {
  /** Keeps the ranges each highlight was given, as `Highlight` does. */
  class FakeHighlight {
    ranges: Range[];
    constructor(...ranges: Range[]) {
      this.ranges = ranges;
    }
  }
  const registry = new Map<string, FakeHighlight>();

  beforeEach(() => {
    registry.clear();
    vi.stubGlobal("Highlight", FakeHighlight);
    vi.stubGlobal("CSS", { highlights: registry });
    invokeMock.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
      if (cmd === "read_openspec_change") {
        const base = demoChange();
        return {
          ...base,
          artifacts: base.artifacts.map((a) =>
            a.id === "proposal"
              ? {
                  ...a,
                  files: [
                    { path: "proposal.md", text: "# One\n\nThe **token** starts here.", unreadable: false },
                    { path: "notes.md", text: "# Two\n\nA **token** ends here.", unreadable: false },
                  ],
                }
              : a,
          ),
        };
      }
      return wired(cmd, args);
    });
  });
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  /** The path of the file whose article holds the current match. */
  function fileOfCurrent(): string | null {
    const range = registry.get("find-match--current")?.ranges[0];
    return range?.startContainer.parentElement?.closest("[data-path]")?.getAttribute("data-path") ?? null;
  }

  it("OCW-FR-NGRN, EFR-FR-NGUE: the matches run through the files in the order they show, each file in its own rendering", async () => {
    await draw();
    await screen.findByText(/starts here/);
    // The first file shows its source; the second stays Rich.
    const first = screen.getByRole("group", { name: "View of proposal.md" });
    await userEvent.click(within(first).getByRole("button", { name: "Source" }));
    await screen.findByText(/# One/);
    expect(
      within(screen.getByRole("group", { name: "View of notes.md" })).getByRole("button", { name: "Rich" }),
    ).toHaveAttribute("aria-pressed", "true");

    // "**token**" in the Source of the first file, "token" alone in the Rich
    // second file: the query with the asterisks matches the first file only.
    const band = await openFind("**token**");
    await waitFor(() => expect(within(band).getByTestId("find-count")).toHaveTextContent("1/1"));
    expect(fileOfCurrent()).toBe("proposal.md");

    await userEvent.clear(within(band).getByLabelText("Find"));
    await userEvent.type(within(band).getByLabelText("Find"), "token");
    await waitFor(() => expect(within(band).getByTestId("find-count")).toHaveTextContent("1/2"));
    expect(fileOfCurrent()).toBe("proposal.md");
    await userEvent.type(within(band).getByLabelText("Find"), "{Enter}");
    expect(within(band).getByTestId("find-count")).toHaveTextContent("2/2");
    expect(fileOfCurrent()).toBe("notes.md");
  });
});
