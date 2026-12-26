/**
 * A CALM diagram hunk in the review of a file in its Editor tab: in a
 * ```` ```calm ```` fence of a Markdown file, and as the whole of an
 * Architecture file (`CAD-calm-architecture-diagrams.md` CAD-FR-EZPB,
 * CAD-FR-GLCQ; `DCR-draft-change-review.md` DCR-FR-JKVA, DCR-FR-XNPE;
 * `PCR-prompt-change-review.md` PCR-FR-DMXE, PCR-FR-GZSV).
 */
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";

vi.mock("mermaid", async () => (await import("../test/mermaidMock")).mermaidModule);
vi.mock("@xyflow/react", async (importOriginal) =>
  (await import("../test/calmMock")).xyflowModule(await importOriginal()),
);

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => {}),
}));
const dispatchMock = vi.fn(async (..._args: unknown[]) => {});
vi.mock("./DraftDiscussion/decisionDispatch", () => ({
  dispatchDecision: (...args: unknown[]) => dispatchMock(...args),
}));

import { Editor } from "./Editor";
import { DiagramComparisonHost } from "./DiagramEditor";
import { resetDiagramEditorForTest } from "./DiagramEditor/store";
import { readCalm, resetCalmForTest } from "../calm/read";
import { CALM_TEMPLATES } from "../calm/templates";
import { EditSessionStore } from "../state/editSessions";
import { resetPromptProposals } from "../state/promptProposals";
import { promptHunkCandidateBuffers } from "../state/candidateBuffers";
import { resetDraftDiscussions } from "../state/draftDiscussion";
import { resetProposalHunks } from "../state/proposalHunks";
import { resetLogBufferForTest } from "../logging";
import { proposal as fixture } from "../test/promptProposalFixtures";
import type { ArtifactType, ProposalHunk, ProposalHunks, PromptChangeProposal } from "../types";

const OLD = CALM_TEMPLATES.find((t) => t.key === "minimal")!.source.trim();
const NEW = CALM_TEMPLATES.find((t) => t.key === "flow")!.source.trim();
const ARCH = "architecture/system.calm.json";
const ARCH_BODY = `${OLD}\n`;
const MD = "docs/system.md";
const FENCE = `\`\`\`calm\n${OLD}\n\`\`\``;
const NEW_FENCE = `\`\`\`calm\n${NEW}\n\`\`\``;
const MD_BODY = `# System\n\nThe architecture.\n\n${FENCE}\n`;

function hunkFor(before: string, after: string, at: number): ProposalHunk {
  return {
    id: "h1",
    kind: "replace",
    revision: 0,
    before,
    after,
    anchor: { lead: "", trail: "", hint_start: at, hint_end: at + before.length },
    diagram: true,
  };
}

function proposalFor(artifactId: string): PromptChangeProposal {
  return fixture({
    id: "prop-1",
    artifactId,
    path: artifactId,
    state: "pending",
    hunkCount: 1,
    counts: { pending: 1, accepted: 0, rejected: 0, discussing: 0, withdrawn: 0 },
    ledger: [{ id: "h1", kind: "replace", state: "pending", edited: false, revision: 0, diagram: true }],
  });
}

interface Backend {
  bodies: Record<string, string>;
  proposal: PromptChangeProposal;
  hunks: ProposalHunks;
}
let backend: Backend;
let sessions: EditSessionStore;

const callsTo = (cmd: string) =>
  invokeMock.mock.calls.filter((c) => c[0] === cmd).map((c) => c[1] as Record<string, unknown>);

function wire() {
  invokeMock.mockImplementation((cmd: string, args: Record<string, unknown> = {}) => {
    switch (cmd) {
      case "append_log_records":
        return Promise.resolve(undefined);
      case "list_comment_threads":
      case "list_discussions":
      case "list_agent_turns":
      case "list_recoverable_agent_turn_failures":
      case "list_personal_agents":
      case "list_project_agents":
        return Promise.resolve([]);
      case "load_artifact_contents_by_id":
        return Promise.resolve({ body: backend.bodies[String(args.id)] ?? "", checksum: "ck-1" });
      case "list_prompt_change_proposals":
        return Promise.resolve([backend.proposal]);
      case "load_prompt_change_proposal_hunks":
        return Promise.resolve(backend.hunks);
      case "load_app_preferences":
        return Promise.resolve({});
      case "accept_prompt_change_hunk":
        return Promise.resolve({
          proposal: { ...backend.proposal, state: "accepted" },
          resolved: true,
          commentId: "c-decision",
          originKind: "artifact_comment",
        });
      default:
        return Promise.reject(new Error(`unexpected command ${cmd}`));
    }
  });
}

function open(artifactId: string, artifactType: ArtifactType, hunk: ProposalHunk) {
  backend.proposal = proposalFor(artifactId);
  backend.hunks = { hunks: [hunk], resolutions: [], checksum: "hk-1", legacy: false };
  render(
    <Editor
      artifactId={artifactId}
      artifactName={artifactId.split("/").pop()}
      artifactType={artifactType}
      sessions={sessions}
      showComments={false}
      showActions={false}
    />,
  );
  render(<DiagramComparisonHost />);
}

const openArchitecture = () =>
  open(ARCH, "architecture", hunkFor(ARCH_BODY.trimEnd(), NEW, 0));
const openFence = () => open(MD, "doc", hunkFor(FENCE, NEW_FENCE, MD_BODY.indexOf(FENCE)));

/** The block of the hunk, once the review drew it. */
async function drawnHunk(): Promise<HTMLElement> {
  return waitFor(() => {
    const el = document.querySelector<HTMLElement>(".hunk--diagram[data-hunk='h1']");
    expect(el).not.toBeNull();
    return el as HTMLElement;
  });
}

beforeAll(async () => {
  // The first read loads the schema validator and the layout engine, under the
  // hook limit and not under the limit of a `findBy`.
  await readCalm(OLD);
});

beforeEach(async () => {
  invokeMock.mockReset();
  dispatchMock.mockClear();
  resetLogBufferForTest();
  resetCalmForTest();
  // A warm cache keeps the layout out of the limit of each `findBy`, also on a
  // slow runner.
  await readCalm(OLD);
  await readCalm(NEW);
  resetPromptProposals();
  resetProposalHunks();
  resetDraftDiscussions();
  resetDiagramEditorForTest();
  promptHunkCandidateBuffers.clear();
  backend = {
    bodies: { [ARCH]: ARCH_BODY, [MD]: MD_BODY },
    proposal: proposalFor(ARCH),
    hunks: { hunks: [], resolutions: [], checksum: "hk-1", legacy: false },
  };
  sessions = new EditSessionStore();
  wire();
});

afterEach(() => {
  cleanup();
  promptHunkCandidateBuffers.clear();
});

describe("a CALM diagram hunk in a Markdown file (DCR-FR-JKVA)", () => {
  it("DCR-FR-JKVA, DCR-FR-XNPE: the new CALM diagram stands in the place of the old fence, as an inline canvas", async () => {
    openFence();
    await screen.findByRole("region", { name: "Proposed edits" });
    const drawn = await drawnHunk();
    expect(
      await within(drawn).findByRole("group", { name: "Proposed CALM architecture diagram" }),
    ).toBeInTheDocument();
    expect(drawn.querySelector(".calm-figure")).not.toBeNull();
    // The figure is the new diagram, not the old one.
    expect(within(drawn).getByText("Payment gateway")).toBeInTheDocument();
    expect(within(drawn).queryByText("Service")).toBeNull();
    // The old fence is hidden and stays in the document as it is.
    expect(document.querySelector(".hunk--diagram-old")).not.toBeNull();
    // DCR-FR-GNJA, DCR-FR-KDBG: a node of the canvas is a step, with its mark in its name.
    expect(within(drawn).getByText("4 steps new, 2 removed")).toBeInTheDocument();
    expect(within(drawn).getByRole("button", { name: "Payment gateway, new step" })).toBeInTheDocument();
  });

  it("CAD-FR-GLCQ, EDT-FR-NZLC: Compare shows the current and the proposed CALM diagram as canvases", async () => {
    openFence();
    await drawnHunk();
    fireEvent.click(await screen.findByRole("button", { name: "Compare diagrams" }));
    const dialog = screen.getByRole("dialog", { name: "Compare diagrams" });
    const current = within(dialog).getByRole("region", { name: "Current diagram" });
    const proposed = within(dialog).getByRole("region", { name: "Proposed diagram" });
    expect(
      await within(current).findByRole("img", { name: "CALM architecture diagram" }),
    ).toBeInTheDocument();
    expect(
      await within(proposed).findByRole("img", { name: "CALM architecture diagram" }),
    ).toBeInTheDocument();
    // Each pane is a canvas and not the JSON source.
    expect(dialog.querySelector(".diagram-comparison__source")).toBeNull();
    // The current pane draws the old diagram and the proposed pane the new one.
    expect(within(current).getByText("Service")).toBeInTheDocument();
    expect(within(current).queryByText("Payment gateway")).toBeNull();
    expect(within(proposed).getByText("Payment gateway")).toBeInTheDocument();
    expect(within(proposed).queryByText("Service")).toBeNull();
  });

  it("DCR-FR-XNPE, CAD-FR-GLCQ: a new CALM source that does not read shows its source and its error, inline and in Compare", async () => {
    const broken = '{"nodes": [';
    open(MD, "doc", hunkFor(FENCE, `\`\`\`calm\n${broken}\n\`\`\``, MD_BODY.indexOf(FENCE)));
    const drawn = await drawnHunk();
    const alert = await within(drawn).findByRole("alert");
    expect(alert).toHaveTextContent(/^Diagram error:/);
    expect(drawn).toHaveTextContent(broken);
    expect(drawn.querySelector(".calm-figure")).toBeNull();
    fireEvent.click(await screen.findByRole("button", { name: "Compare diagrams" }));
    const dialog = screen.getByRole("dialog", { name: "Compare diagrams" });
    const proposed = within(dialog).getByRole("region", { name: "Proposed diagram" });
    expect(await within(proposed).findByRole("alert")).toHaveTextContent(/^Diagram error:/);
    expect(within(proposed).getByLabelText("Proposed diagram source")).toHaveTextContent(broken);
    const current = within(dialog).getByRole("region", { name: "Current diagram" });
    expect(
      await within(current).findByRole("img", { name: "CALM architecture diagram" }),
    ).toBeInTheDocument();
  });
});

describe("a diagram hunk of an Architecture file (CAD-FR-EZPB)", () => {
  it("CAD-FR-EZPB, DCR-FR-HBTM: the Diagram view stays and shows the proposed diagram, the chip, and the review bar", async () => {
    openArchitecture();
    const bar = await screen.findByRole("region", { name: "Proposed edits" });
    expect(bar).toBeInTheDocument();
    const review = await screen.findByTestId("architecture-review");
    const drawn = await drawnHunk();
    expect(review.contains(drawn)).toBe(true);
    expect(
      await within(drawn).findByRole("group", { name: "Proposed CALM architecture diagram" }),
    ).toBeInTheDocument();
    expect(screen.getByTestId("architecture-view-toggle")).toHaveAccessibleName(
      "Show architecture source",
    );
    for (const name of ["Accept", "Reject", "Compare diagrams", "View proposed diagram"]) {
      expect(await screen.findByRole("button", { name })).toBeInTheDocument();
    }
  });

  it("CAD-FR-EZPB, DCR-FR-TLXH: Zoom shows the proposed architecture in the CALM viewer", async () => {
    openArchitecture();
    await drawnHunk();
    fireEvent.click(await screen.findByRole("button", { name: "View proposed diagram" }));
    const viewer = screen.getByRole("dialog", { name: "View CALM architecture" });
    expect(await within(viewer).findByTestId("calm-flow")).toBeInTheDocument();
    expect(within(viewer).getAllByText("Payment gateway").length).toBeGreaterThan(0);
    expect(within(viewer).queryByRole("button", { name: "Accept" })).toBeNull();
  });

  it("CAD-FR-GLCQ: Compare shows the whole file before and after as CALM canvases", async () => {
    openArchitecture();
    await drawnHunk();
    fireEvent.click(await screen.findByRole("button", { name: "Compare diagrams" }));
    const dialog = screen.getByRole("dialog", { name: "Compare diagrams" });
    for (const [name, shown, absent] of [
      ["Current diagram", "Service", "Payment gateway"],
      ["Proposed diagram", "Payment gateway", "Service"],
    ]) {
      const pane = within(dialog).getByRole("region", { name });
      expect(
        await within(pane).findByRole("img", { name: "CALM architecture diagram" }),
      ).toBeInTheDocument();
      expect(within(pane).getByText(shown)).toBeInTheDocument();
      expect(within(pane).queryByText(absent)).toBeNull();
    }
  });

  it("CAD-FR-EZPB, PCR-FR-GZSV: the Source view shows the review on the file text", async () => {
    openArchitecture();
    await drawnHunk();
    fireEvent.click(screen.getByTestId("architecture-view-toggle"));
    await waitFor(() => expect(screen.queryByTestId("architecture-review")).toBeNull());
    const surface = document.querySelector<HTMLElement>(".editor__source-review-text");
    expect(surface).not.toBeNull();
    // The whole-file hunk is placed on the text, with the whole new file.
    const placed = await waitFor(() => {
      const el = surface!.querySelector<HTMLElement>("[data-hunk='h1']");
      expect(el).not.toBeNull();
      return el as HTMLElement;
    });
    expect(placed.closest(".hunk--lost")).toBeNull();
    expect(surface).toHaveTextContent(NEW.replace(/\s+/g, " ").slice(0, 120));
    expect(surface!.getAttribute("contenteditable")).not.toBe("true");
    expect(await screen.findByRole("button", { name: "Compare diagrams" })).toBeInTheDocument();
    fireEvent.click(screen.getByTestId("architecture-view-toggle"));
    expect(await screen.findByTestId("architecture-review")).toBeInTheDocument();
  });

  it("DCR-FR-13: Accept decides the hunk through the decision path of the file", async () => {
    openArchitecture();
    await drawnHunk();
    fireEvent.click(await screen.findByRole("button", { name: "Accept" }));
    await waitFor(() => expect(callsTo("accept_prompt_change_hunk")).toHaveLength(1));
    expect(callsTo("accept_prompt_change_hunk")[0]).toMatchObject({ hunkId: "h1" });
  });

  it("DCR-FR-XNPE: a rejected hunk shows the current diagram, marked rejected in words", async () => {
    open(ARCH, "architecture", hunkFor(ARCH_BODY.trimEnd(), NEW, 0));
    // The ledger is what the review reads the state from.
    await drawnHunk();
    cleanup();
    const rejected = proposalFor(ARCH);
    rejected.ledger = [{ ...rejected.ledger[0], state: "rejected" }];
    rejected.counts = { ...rejected.counts, pending: 0, rejected: 1 };
    resetPromptProposals();
    resetProposalHunks();
    backend.proposal = rejected;
    render(
      <Editor
        artifactId={ARCH}
        artifactName="system.calm.json"
        artifactType="architecture"
        sessions={new EditSessionStore()}
        showComments={false}
        showActions={false}
      />,
    );
    expect(await screen.findByText("Diagram edit rejected")).toBeInTheDocument();
    expect(document.querySelector(".hunk--diagram[data-hunk='h1']")).toBeNull();
    // The diagram that stays is the current one.
    const marked = document.querySelector<HTMLElement>(".hunk--diagram-marked");
    expect(marked).not.toBeNull();
    expect((await within(marked!).findAllByText("Service")).length).toBeGreaterThan(0);
    expect(within(marked!).queryByText("Payment gateway")).toBeNull();
  });
});
