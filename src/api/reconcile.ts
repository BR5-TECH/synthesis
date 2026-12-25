/**
 * The Reconcile operations (`RCN-reconcile.md`) and the publish of a proof of
 * delivery (`POD-proof-of-delivery.md` POD-FR-PPPU).
 *
 * One part of the typed wrappers over the backend's `#[tauri::command]` set;
 * `./index.ts` carries the whole rule these files are written under.
 */
import { invoke } from "./invoke";
import type { PublishedProof, ReconcileFinding, ReconcileFindings, ReconcileStart } from "../types/reconcile";

/** RCN-FR-GKGH: `"list reconcile findings"`. */
export const listReconcileFindings = () => invoke<ReconcileFindings>("list_reconcile_findings");

/** RCN-FR-OMRR: `"dismiss reconcile finding (id)"`. */
export const dismissReconcileFinding = (id: string) =>
  invoke<ReconcileFinding[]>("dismiss_reconcile_finding", { id });

/** RCN-FR-EEIF: `"start reconcile"`. */
export const startReconcile = () => invoke<ReconcileStart>("start_reconcile");

/** POD-FR-PPPU: `"publish proof (run_id)"`. */
export const publishProof = (runId: string) => invoke<PublishedProof>("publish_proof", { runId });
