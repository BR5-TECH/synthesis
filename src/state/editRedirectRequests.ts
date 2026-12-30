/**
 * The choice dialog of the edit redirect, as a request that the shell mounts
 * (`EDR-edit-redirect.md` EDR-FR-BNWF, `SNV-shell-navigation.md` SNV-FR-56).
 *
 * A surface asks for the choice and awaits the answer. The shell mounts the
 * dialog for the request and closes every other overlay when it opens. An
 * overlay that opens after it settles the request as cancelled.
 */
import type { DestinationOption, EditRedirect } from "../types";

export interface EditRedirectRequest {
  /** A counter, so two requests never share a key. */
  id: number;
  /** The active branch, which the dialog names (EDR-FR-BKLM). */
  branch: string;
  /** The name of the file without its folder (EDR-FR-TOHN). */
  fileName: string;
}

/**
 * What the dialog answers: the redirect it recorded for a stream choice, the
 * choice to write the branch directly (which the gate confirms, then
 * records), or null when the author closed the dialog (EDR-FR-YEHB).
 */
export type EditRedirectAnswer = { kind: "stream"; redirect: EditRedirect } | { kind: "direct" } | null;

/** EDR-FR-VWSD: the dialog for the accepted edits of a proposal. */
export interface DestinationRequest {
  id: number;
  proposalId: string;
  fileName: string;
  /** How many edits the dialog is about. */
  count: number;
  /** What follows the choice: an accept, or nothing (EDR-FR-VCLY). */
  then: "use" | "accept";
  /** EDR-FR-BNWF: the control that asked. Its surface can disable it before the dialog opens. */
  opener?: HTMLElement | null;
}

type Pending =
  | { form: "typed"; request: EditRedirectRequest; settle: (answer: EditRedirectAnswer) => void }
  | { form: "proposal"; request: DestinationRequest; settle: (answer: DestinationOption | null) => void };

let pending: Pending | null = null;
let seq = 0;
const listeners = new Set<() => void>();
let opening: (() => void) | null = null;

function notify() {
  for (const listener of listeners) listener();
}

export function subscribeEditRedirectRequest(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/** The request the shell mounts, or `null`. */
export function currentEditRedirectRequest(): Pending | null {
  return pending;
}

/** SNV-FR-56: what the shell closes when the dialog opens. */
export function setEditRedirectOpening(next: (() => void) | null): void {
  opening = next;
}

/** Open the dialog and resolve with the answer of the author. */
export function requestEditRedirectChoice(
  request: Omit<EditRedirectRequest, "id">,
): Promise<EditRedirectAnswer> {
  dismissEditRedirectRequest();
  opening?.();
  return new Promise<EditRedirectAnswer>((resolve) => {
    pending = { form: "typed", request: { ...request, id: ++seq }, settle: resolve };
    notify();
  });
}

/** EDR-FR-VWSD: open the dialog for a proposal. It answers the place, or null after a cancel. */
export function requestDestinationChoice(request: Omit<DestinationRequest, "id">): Promise<DestinationOption | null> {
  dismissEditRedirectRequest();
  opening?.();
  return new Promise((resolve) => {
    pending = { form: "proposal", request: { ...request, id: ++seq }, settle: resolve };
    notify();
  });
}

/** Answer the open request, if there is one. */
export function settleEditRedirectRequest(answer: EditRedirectAnswer): void {
  const open = pending;
  if (open?.form !== "typed") return;
  pending = null;
  notify();
  open.settle(answer);
}

/** Answer the open request for a proposal, if there is one. */
export function settleDestinationRequest(answer: DestinationOption | null): void {
  const open = pending;
  if (open?.form !== "proposal") return;
  pending = null;
  notify();
  open.settle(answer);
}

/** SNV-FR-56: another overlay opened, so the dialog closes. */
export function dismissEditRedirectRequest(): void {
  settleEditRedirectRequest(null);
  settleDestinationRequest(null);
}

export function resetEditRedirectRequestsForTest(): void {
  const open = pending;
  pending = null;
  open?.settle(null);
  opening = null;
  listeners.clear();
}
