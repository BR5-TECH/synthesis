/**
 * Where the accepted edits of a proposal go, as the client holds it
 * (`PCR-prompt-change-review.md` PCR-FR-KDGK to PCR-FR-PFLH).
 *
 * One reading for each proposal, so the card, the review bar, and an accept show
 * and use the same place. The backend resolves the place; nothing here does.
 */
import { useEffect, useSyncExternalStore } from "react";

import * as api from "../api";
import { onEditRedirectChanged, onPromptChangeProposalsChanged } from "../events";
import { onFactoryChanged } from "../factoryEvents";
import { logInfo, logWarn } from "../logging";
import { EDIT_DESTINATION_ERRORS, undecidedCount, type DestinationOption, type EditDestination, type EditDestinationChoice, type EditDestinations, type PromptChangeProposal } from "../types";
import { requestDestinationChoice } from "./editRedirectRequests";
import { ensureMainBranchWrite, runMainBranchWrite, WRITE_CANCELLED, type WriteCancelled } from "./mainBranchWrite";
import { onResync } from "./resync";

let held: ReadonlyMap<string, EditDestinations> = new Map();
/** The proposals that a surface shows now, each with the count of its readers. */
const wanted = new Map<string, number>();
/** The newest read of a proposal. An older answer is dropped. */
const asked = new Map<string, number>();
let seq = 0;
const listeners = new Set<() => void>();

const emit = () => listeners.forEach((l) => l());
const subscribe = (listener: () => void) => {
  listeners.add(listener);
  return () => void listeners.delete(listener);
};

function keep(proposalId: string, answer: EditDestinations): void {
  held = new Map(held).set(proposalId, answer);
  emit();
}

/** Read the place of a proposal. A failed read keeps what is held, and says null where nothing is. */
async function read(proposalId: string): Promise<EditDestinations | null> {
  const mine = ++seq;
  asked.set(proposalId, mine);
  try {
    const answer = await api.getEditDestinations(proposalId);
    if (asked.get(proposalId) === mine) keep(proposalId, answer);
    return answer;
  } catch (error) {
    logWarn(["frontend"], "the destination of an edit could not be read", { proposalId, error: String(error) });
    return held.get(proposalId) ?? null;
  }
}

const readShown = () => [...wanted.keys()].forEach((id) => void read(id));
onResync(readShown);

/**
 * PCR-FR-PFLH: what can move the place of a proposal. A change of the worktree or of
 * its branch drops each reading of the project (`resetEditDestinations`), and the
 * surfaces then read again.
 */
function useFollowing(proposalId: string | null): void {
  useEffect(() => {
    if (proposalId === null) return;
    wanted.set(proposalId, (wanted.get(proposalId) ?? 0) + 1);
    void read(proposalId);
    const again = () => void read(proposalId);
    const pending = [
      onPromptChangeProposalsChanged(({ proposal }) => proposal.id === proposalId && again()),
      onFactoryChanged(again),
      onEditRedirectChanged(again),
    ];
    return () => {
      const left = (wanted.get(proposalId) ?? 1) - 1;
      if (left > 0) wanted.set(proposalId, left);
      else wanted.delete(proposalId);
      pending.forEach((p) => void p.then((un) => un()).catch(() => {}));
    };
  }, [proposalId]);
}

/** PCR-FR-KDGK: the place of a proposal, or null until it is read. */
export function useEditDestinations(proposalId: string | null): EditDestinations | null {
  useFollowing(proposalId);
  const map = useSyncExternalStore(subscribe, () => held, () => held);
  return proposalId === null ? null : (map.get(proposalId) ?? null);
}

/** What the dialog and the line say about the edits that they place. */
export interface PlacedEdits {
  proposalId: string;
  /** The name of the file without its folder. */
  fileName: string;
  /** How many edits the accept is about. */
  count: number;
}

/** The edits of a proposal that wait. */
export const waitingEdits = (proposal: PromptChangeProposal): PlacedEdits => ({
  proposalId: proposal.id,
  fileName: proposal.path.split("/").pop() ?? proposal.path,
  count: undecidedCount(proposal.counts),
});

/**
 * EDR-FR-VCLY: record the choice of the author, and answer the option that the
 * backend then gives. A refusal rejects with the text of the backend.
 */
export async function chooseDestination(proposalId: string, choice: EditDestinationChoice): Promise<DestinationOption | null> {
  const answer = await api.setPromptChangeDestination(proposalId, choice);
  asked.set(proposalId, ++seq);
  keep(proposalId, answer);
  logInfo(["frontend"], "the destination of an edit was chosen", { proposalId, kind: choice.kind });
  return answer.selected;
}

/** PCR-FR-KDGK: **Change…**. */
export async function changeDestination(edits: PlacedEdits): Promise<void> {
  await requestDestinationChoice({ ...edits, then: "use", opener: focused() });
}

/** The control that had the focus last. A surface can disable it before the accept comes here. */
let lastFocused: HTMLElement | null = null;
if (typeof document !== "undefined") {
  document.addEventListener("focusin", (event) => void (lastFocused = event.target as HTMLElement), true);
}

/** EDR-FR-BNWF: the control that asked, which gets the focus back after the dialog. */
function focused(): HTMLElement | null {
  if (typeof document === "undefined") return null;
  const now = document.activeElement as HTMLElement | null;
  return now && now !== document.body ? now : lastFocused;
}

/** The author closed a dialog, so nothing is accepted. */
const CANCELLED = Symbol("no destination");

/** PCR-FR-FGZQ: the place of an accept. The dialog opens where there is none. */
async function placeOf(edits: PlacedEdits, opener: HTMLElement | null): Promise<DestinationOption | null | typeof CANCELLED> {
  const known = held.get(edits.proposalId) ?? (await read(edits.proposalId));
  // With no reading, the backend finds the place, and refuses where there is none.
  if (known === null) return null;
  if (known.selected) return known.selected;
  return (await requestDestinationChoice({ ...edits, then: "accept", opener })) ?? CANCELLED;
}

/**
 * INB-FR-BSWG: settle the place of edits that another operation accepts, with the
 * confirmation of a main branch. It answers false after a cancel.
 */
export async function settleDestination(edits: PlacedEdits): Promise<boolean> {
  const place = await placeOf(edits, focused());
  if (place === CANCELLED) return false;
  const kind = place?.destination.kind;
  if (kind === "stream" || kind === "task_start") return true;
  return ensureMainBranchWrite("accept_change", kind === "worktree" ? (place?.branch ?? null) : null);
}

/** The place is gone, or there is none, so the author has to choose. */
const needsPlace = (error: unknown) => Object.values(EDIT_DESTINATION_ERRORS).some((code) => String(error).includes(code));

/** Whether a write there stays outside the active worktree. */
export const isElsewhere = (destination: EditDestination | undefined): boolean => destination !== undefined && destination.kind !== "active";

/**
 * PCR-FR-FGZQ, PCR-FR-AXPW: accept edits at the place that the line shows. The
 * confirmation of a main branch comes first where the place is on one
 * (MBW-FR-DBGA). `invoke` gets the place, or undefined where the backend has to
 * find it.
 */
export async function acceptAtDestination<T>(
  edits: PlacedEdits,
  invoke: (destination: EditDestination | undefined) => Promise<T>,
): Promise<T | WriteCancelled> {
  // Read before the surface disables the control.
  const opener = focused();
  const run = (place: DestinationOption | null) => {
    const kind = place?.destination.kind;
    // A stream and the start of a task are no main branch (MBW-FR-FNDJ).
    const ensured = kind === "stream" || kind === "task_start";
    const branch = kind === "worktree" ? (place?.branch ?? null) : null;
    return runMainBranchWrite("accept_change", () => invoke(place?.destination), { ensured, branch });
  };
  const place = await placeOf(edits, opener);
  if (place === CANCELLED) return WRITE_CANCELLED;
  try {
    return await run(place);
  } catch (error) {
    // The place went between the line and the click, so the author chooses again.
    if (!needsPlace(error)) throw error;
    logInfo(["frontend"], "the place of an edit was gone at the accept", { proposalId: edits.proposalId });
    void read(edits.proposalId);
    const chosen = await requestDestinationChoice({ ...edits, then: "accept", opener });
    return chosen ? run(chosen) : WRITE_CANCELLED;
  }
}

/** The words of a place: `Goes to the branch of` **name**. */
export function destinationWords(option: DestinationOption): { lead: string; name: string; tail: string } {
  const { destination, name, branch, isTask } = option;
  switch (destination.kind) {
    case "task_start":
      return { lead: "Goes in with", name, tail: ", when it starts" };
    case "stream":
      return { lead: isTask ? "Goes to the branch of" : "Goes to the stream", name, tail: "" };
    case "worktree":
      return { lead: "Goes to the worktree", name, tail: "" };
    case "active":
      return { lead: "Goes to", name: branch ?? name, tail: "" };
  }
}

/** The project or its worktree changed, so each reading is of another place. */
export function resetEditDestinations(): void {
  held = new Map();
  asked.clear();
  emit();
  readShown();
}

export function resetEditDestinationsForTest(): void {
  held = new Map();
  wanted.clear();
  asked.clear();
}
