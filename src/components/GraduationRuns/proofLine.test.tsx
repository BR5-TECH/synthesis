/**
 * GRU-FR-DRXO / GRU-FR-UZRE / GRU-FR-GEAT / GRU-FR-IHCV / GRU-FR-YSTV: the
 * proof line of a run, the `proving` state, and the restricted proof viewer.
 * GRU-FR-BWXD / GRU-FR-WPBK / GRU-FR-OKZJ / GRU-FR-ROBY: the proof overlay.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { invoke } from "@tauri-apps/api/core";

import { resetLogBufferForTest } from "../../logging";
import { actionsFor, conditionSentence, isWorking, stageDescriptorsFor, stateLabelOf } from "../../state/graduation";
import { makeRun } from "../../test/graduationFixtures";
import { holdsQueue, isAgentWork } from "../../types";
import { restrictedProofDocument, proofSize, PROOF_CSP } from "../ProofViewer";
import { resetProofOverlayForTest } from "../../state/proofOverlay";
import { ProofOverlayHost } from "../ProofOverlay";
import { ProofLine } from "./proofLine";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(() => Promise.resolve(() => {})) }));
const invoked = vi.mocked(invoke);

let answers: Record<string, (args: unknown) => Promise<unknown>>;

beforeEach(() => {
  resetLogBufferForTest();
  resetProofOverlayForTest();
  answers = {
    get_draft_proof_status: () => Promise.resolve({ state: "saved", draftId: "d1", runId: "r1" }),
  };
  invoked.mockReset();
  invoked.mockImplementation((command: string, args?: unknown) => {
    if (command === "append_log_records") return Promise.resolve();
    const answer = answers[command];
    return answer ? answer(args) : Promise.reject(new Error(`unexpected command ${command}`));
  });
});
afterEach(cleanup);

const SAVED = (size: number) => ({ state: "saved" as const, draftId: "d1", size });
const PAGE = { html: "<p>Done</p>", size: 10, runId: "r1", runName: "Run r1" };

describe("the proving state", () => {
  it("GRU-FR-DRXO: a proving run is agent work that holds its queue, reads Proving, and offers Pause and Discard", () => {
    const run = makeRun("r1", "proving");
    expect(stateLabelOf(run)).toBe("Proving");
    expect(conditionSentence(run)).toBe("Making the proof of delivery");
    expect(actionsFor(run)).toEqual(expect.arrayContaining(["pause", "discard"]));
    expect(actionsFor(run)).not.toContain("continue");
    expect(holdsQueue("proving")).toBe(true);
    expect(isAgentWork("proving")).toBe(true);
    expect(isWorking("proving")).toBe(true);
  });

  it("GRU-FR-YSTV, GRU-FR-DRXO: a proving run keeps the four stages of every run in the same order", () => {
    const ids = stageDescriptorsFor(makeRun("r1", "proving")).map((s) => s.id);
    expect(ids).toEqual(stageDescriptorsFor(makeRun("r2", "working")).map((s) => s.id));
    expect(ids).toHaveLength(4);
  });
});

describe("ProofLine", () => {
  it("GRU-FR-DRXO: a proving run says the proof is being made and that the work is committed, with no action", () => {
    render(<ProofLine run={makeRun("r1", "proving", { proof: { state: "running" } })} onChanged={() => {}} />);
    expect(screen.getByTestId("graduation-proof")).toHaveTextContent("Making the proof of delivery");
    expect(screen.getByTestId("graduation-proof")).toHaveTextContent("already committed");
    expect(screen.queryByRole("button")).toBeNull();
  });

  it("GRU-FR-IHCV: a proof step that runs on a completed run has the line and no action; off renders nothing", () => {
    const { rerender } = render(
      <ProofLine run={makeRun("r1", "completed", { proof: { state: "running" } })} onChanged={() => {}} />,
    );
    expect(screen.getByTestId("graduation-proof")).toHaveTextContent("Making the proof of delivery");
    expect(screen.queryByRole("button")).toBeNull();
    rerender(<ProofLine run={makeRun("r1", "completed", { proof: { state: "off" } })} onChanged={() => {}} />);
    expect(screen.queryByTestId("graduation-proof")).toBeNull();
    rerender(<ProofLine run={makeRun("r1", "completed")} onChanged={() => {}} />);
    expect(screen.queryByTestId("graduation-proof")).toBeNull();
  });

  it("GRU-FR-UZRE: a missing proof says why, and Make proof again invokes restart_proof_step", async () => {
    const changed = vi.fn();
    answers.restart_proof_step = () => Promise.resolve(makeRun("r1", "completed"));
    render(
      <ProofLine
        run={makeRun("r1", "completed", { proof: { state: "missing", error: "timed_out" } })}
        onChanged={changed}
      />,
    );
    expect(screen.getByTestId("graduation-proof")).toHaveTextContent("Proof of delivery missing.");
    expect(screen.getByTestId("graduation-proof")).toHaveTextContent("reached its time limit");
    await userEvent.click(screen.getByRole("button", { name: "Make proof again" }));
    expect(invoked).toHaveBeenCalledWith("restart_proof_step", { runId: "r1" });
    expect(changed).toHaveBeenCalled();
  });

  it("GRU-FR-UZRE: a refused restart shows its reason in words on the line", async () => {
    answers.restart_proof_step = () => Promise.reject("queue_busy");
    render(
      <ProofLine run={makeRun("r1", "completed", { proof: { state: "missing", error: "file_missing" } })} onChanged={() => {}} />,
    );
    await userEvent.click(screen.getByRole("button", { name: "Make proof again" }));
    expect(await screen.findByTestId("graduation-proof-refusal")).toHaveTextContent("Another run holds the queue");
  });

  it("GRU-FR-GEAT, GRU-FR-BWXD: a saved proof shows its size, and Open proof shows the page of read_proof in the proof overlay, in a sandboxed frame", async () => {
    answers.read_proof = () =>
      Promise.resolve({ html: "<html><head></head><body>Done</body></html>", size: 2048, runId: "r1", runName: "Run r1" });
    render(
      <>
        <ProofLine run={makeRun("r1", "completed", { proof: SAVED(2048) })} onChanged={() => {}} />
        <ProofOverlayHost />
      </>,
    );
    expect(screen.getByTestId("graduation-proof")).toHaveTextContent("Proof of delivery · 2.0 KB");
    await userEvent.click(await screen.findByRole("button", { name: "Open proof" }));
    expect(invoked).toHaveBeenCalledWith("get_draft_proof_status", { draftId: "d1" });
    expect(invoked).toHaveBeenCalledWith("read_proof", { runId: "r1" });
    const frame = await screen.findByTestId("proof-viewer-frame");
    expect(frame.getAttribute("sandbox")).toBe("");
    expect(frame.getAttribute("srcdoc")).toContain(PROOF_CSP);
    expect(screen.getByTestId("proof-viewer")).toHaveTextContent("Scripts and network loads are off.");
    const overlay = screen.getByRole("dialog", { name: "Proof of delivery · Run r1" });
    expect(overlay).toContainElement(frame);
    expect(overlay).toHaveTextContent("2.0 KB");
    expect(screen.getByTestId("graduation-proof")).not.toContainElement(frame);
  });

  it.each([
    { status: { state: "saved", draftId: "d1", runId: "r9" }, words: "A later run replaced the proof." },
    { status: { state: "not_here", draftId: "d1" }, words: "The proof is not yet on this machine." },
    { status: { state: "none" }, words: "The draft of this run holds no proof." },
  ])("GRU-FR-GEAT: a saved proof that the draft does not hold offers no action: $words", async ({ status, words }) => {
    answers.get_draft_proof_status = () => Promise.resolve(status);
    render(<ProofLine run={makeRun("r1", "completed", { proof: SAVED(10) })} onChanged={() => {}} />);
    expect(await screen.findByText(words)).toBeInTheDocument();
    expect(screen.queryByRole("button")).toBeNull();
  });

  it("GRU-FR-GEAT: a saved record that names no source draft renders no line", () => {
    render(<ProofLine run={makeRun("r1", "completed", { proof: { state: "saved", size: 10 } })} onChanged={() => {}} />);
    expect(screen.queryByTestId("graduation-proof")).toBeNull();
  });

  it.each([
    { way: "Escape", shift: false, stop: 0 },
    { way: "Close", shift: true, stop: 1 },
    { way: "a click outside", shift: false, stop: 0 },
  ])("GRU-FR-WPBK, GRU-FR-OKZJ: the overlay keeps the focus on Close and the page, and $way closes it and gives the focus back", async ({ way, shift, stop }) => {
    answers.read_proof = () => Promise.resolve(PAGE);
    render(
      <>
        <ProofLine run={makeRun("r1", "completed", { proof: SAVED(10) })} onChanged={() => {}} />
        <ProofOverlayHost />
      </>,
    );
    const open = await screen.findByRole("button", { name: "Open proof" });
    await userEvent.click(open);
    const close = await screen.findByRole("button", { name: "Close" });
    await waitFor(() => expect(close).toHaveFocus());
    await userEvent.tab({ shift });
    expect(screen.getByTestId("proof-viewer-frame")).toHaveFocus();
    // A browser moves Tab out of the frame to the stop beside it.
    const stops = screen.getByRole("dialog").querySelectorAll<HTMLElement>('span[tabindex="0"]');
    act(() => stops[stop].focus());
    expect(close).toHaveFocus();
    if (way === "Escape") await userEvent.keyboard("{Escape}");
    else if (way === "Close") await userEvent.click(close);
    else await userEvent.click(screen.getByTestId("proof-overlay-scrim"));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(open).toHaveFocus();
  });

  it.each([
    { name: "a new line", remount: true },
    { name: "the same line", remount: false },
  ])("GRU-FR-ROBY: a page whose read ends after another run is selected opens no overlay, with $name", async ({ remount }) => {
    let finish: (page: unknown) => void = () => {};
    answers.read_proof = () => new Promise((resolve) => (finish = resolve));
    // Each run has a draft of its own, so each line reads the status of its run.
    answers.get_draft_proof_status = (args) => {
      const { draftId } = args as { draftId: string };
      return Promise.resolve({ state: "saved", draftId, runId: draftId.slice(2) });
    };
    const line = (id: string) => (
      <>
        <ProofLine key={remount ? id : "line"} run={makeRun(id, "completed", { proof: { ...SAVED(10), draftId: `d-${id}` } })} onChanged={() => {}} />
        <ProofOverlayHost />
      </>
    );
    const { rerender } = render(line("r1"));
    await userEvent.click(await screen.findByRole("button", { name: "Open proof" }));
    rerender(line("r2"));
    await waitFor(() => expect(screen.getByRole("button", { name: "Open proof" })).toBeEnabled());
    await act(async () => finish(PAGE));
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("GRU-FR-GEAT: a refused read shows its reason in words", async () => {
    answers.read_proof = () => Promise.reject({ code: "proof_not_saved", message: "x" });
    render(
      <>
        <ProofLine run={makeRun("r1", "completed", { proof: SAVED(10) })} onChanged={() => {}} />
        <ProofOverlayHost />
      </>,
    );
    await userEvent.click(await screen.findByRole("button", { name: "Open proof" }));
    expect(await screen.findByTestId("graduation-proof-refusal")).toHaveTextContent("The proof is not saved.");
    expect(screen.queryByRole("dialog")).toBeNull();
  });
});

describe("the guard of the page", () => {
  it("GRU-FR-GEAT, MGD-FR-FCUO: the guard is the first child of the head of the parsed page", () => {
    const guarded = /<head><meta http-equiv="Content-Security-Policy" content="[^"]*"><base target="_blank">/;
    expect(restrictedProofDocument("<html><head><title>x</title></head></html>")).toMatch(guarded);
    expect(restrictedProofDocument("<html lang=en><body>x</body></html>")).toMatch(guarded);
    expect(restrictedProofDocument("<p>x</p>")).toMatch(guarded);
    expect(restrictedProofDocument("<p>x</p>")).toContain("default-src 'none'");
  });

  it("GRU-FR-GEAT, MGD-FR-FCUO: a <header>, a <head> in a comment, or text before the head cannot move the guard out of the head", () => {
    const header = new DOMParser().parseFromString(restrictedProofDocument("<html><body><header>h</header></body></html>"), "text/html");
    expect(header.head.firstElementChild?.getAttribute("http-equiv")).toBe("Content-Security-Policy");
    const comment = new DOMParser().parseFromString(restrictedProofDocument("<!-- <head> --><p>x</p>"), "text/html");
    expect(comment.head.firstElementChild?.getAttribute("http-equiv")).toBe("Content-Security-Policy");
    const early = restrictedProofDocument('<img src="https://example.invalid/a.png"><html><head></head></html>');
    const parsed = new DOMParser().parseFromString(early, "text/html");
    expect(parsed.head.firstElementChild?.getAttribute("http-equiv")).toBe("Content-Security-Policy");
  });

  it("GRU-FR-GEAT, MGD-FR-FCUO: a refresh, a base, a link, a script, a form, an embed and each on* handler are removed", () => {
    const page =
      '<html><head><meta http-equiv="refresh" content="0;url=https://example.invalid/"><base href="https://example.invalid/">' +
      '<link rel="stylesheet" href="https://example.invalid/a.css"><script>1</script></head>' +
      '<body onload="x()"><form action="https://example.invalid/"><input></form><iframe src="https://example.invalid/"></iframe>' +
      '<object data="x"></object><embed src="x"><p onclick="y()">kept</p></body></html>';
    const out = new DOMParser().parseFromString(restrictedProofDocument(page), "text/html");
    expect(out.querySelectorAll("meta")).toHaveLength(1);
    expect(out.querySelector("meta")?.getAttribute("http-equiv")).toBe("Content-Security-Policy");
    expect(out.querySelectorAll("base")).toHaveLength(1);
    expect(out.querySelector("base")?.getAttribute("href")).toBeNull();
    expect(out.querySelectorAll("link, script, form, iframe, object, embed")).toHaveLength(0);
    expect(out.body.getAttribute("onload")).toBeNull();
    expect(out.querySelector("p")?.getAttribute("onclick")).toBeNull();
    expect(out.querySelector("p")?.textContent).toBe("kept");
  });

  it("GRU-FR-GEAT: the size of a page reads in bytes or MB", () => {
    expect(proofSize(12)).toBe("12 bytes");
    expect(proofSize(3 * 1024 * 1024)).toBe("3.0 MB");
  });
});
