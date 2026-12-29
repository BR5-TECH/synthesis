/**
 * The Factory events (`FOR-factory-orchestrator.md`, `DIB-decision-inbox.md`,
 * `SPL-spend-and-limits.md`, `HLI-hld-index.md`). Each listener is scoped to
 * the project of this window (PWN-FR-AINZ).
 *
 * A file of its own, beside `./events.ts`, which holds the other channels.
 */
import type { UnlistenFn } from "@tauri-apps/api/event";
import { listenProject } from "./projectEvents";
import { alsoAfterResync } from "./state/resync";
import type {
  FactoryChangedPayload,
  FactoryInboxChangedPayload,
  FactorySpendChangedPayload,
} from "./types/factory";
import type { DriftChangedPayload } from "./types/drift";
import type { IntakeChangedPayload } from "./types/intake";
import type { ReconcileFindingsChangedPayload } from "./types/reconcile";

/** FOR-FR-MDXF: a status or the plan revision changed. */
export const FACTORY_CHANGED = "factory-changed";
/** HLI-FR-LDDU: an HLD file or the HLD files of the settings changed. */
export const HLD_INDEX_CHANGED = "hld-index-changed";
/** DIB-FR-YWOK: the derived inbox differs from the last emission. */
export const FACTORY_INBOX_CHANGED = "factory-inbox-changed";
/** FIN-FR-ULRB: a request from outside changed. */
export const INTAKE_CHANGED = "intake-changed";
/** FBR-FR-MUUW: the focus or a focus proposal changed. */
export const FACTORY_BRIEF_CHANGED = "factory-brief-changed";
/** MNT contract surface: the Maintainer acted. */
export const MAINTAINER_ACTIONS_CHANGED = "maintainer-actions-changed";
/** SPL-FR-FAEL: a spend record or a limit was stored. */
export const FACTORY_SPEND_CHANGED = "factory-spend-changed";
/** RCN-FR-YMXX: a Reconcile finding changed. */
export const RECONCILE_FINDINGS_CHANGED = "reconcile-findings-changed";
/** DRF-FR-VBVF: a drift check changed. */
export const DRIFT_CHANGED = "drift-changed";

export const onFactoryChanged = (
  handler: (payload: FactoryChangedPayload) => void,
): Promise<UnlistenFn> =>
  listenProject<FactoryChangedPayload>(FACTORY_CHANGED, (e) => handler(e.payload));

export const onHldIndexChanged = (handler: () => void): Promise<UnlistenFn> =>
  alsoAfterResync(listenProject(HLD_INDEX_CHANGED, () => handler()), handler);

export const onFactoryInboxChanged = (
  handler: (payload: FactoryInboxChangedPayload) => void,
): Promise<UnlistenFn> =>
  listenProject<FactoryInboxChangedPayload>(FACTORY_INBOX_CHANGED, (e) => handler(e.payload));

export const onFactoryBriefChanged = (handler: () => void): Promise<UnlistenFn> =>
  listenProject(FACTORY_BRIEF_CHANGED, () => handler());

export const onMaintainerActionsChanged = (handler: () => void): Promise<UnlistenFn> =>
  alsoAfterResync(listenProject(MAINTAINER_ACTIONS_CHANGED, () => handler()), handler);

export const onFactorySpendChanged = (
  handler: (payload: FactorySpendChangedPayload) => void,
): Promise<UnlistenFn> =>
  listenProject<FactorySpendChangedPayload>(FACTORY_SPEND_CHANGED, (e) => handler(e.payload));

export const onIntakeChanged = (handler: (payload: IntakeChangedPayload) => void): Promise<UnlistenFn> =>
  listenProject<IntakeChangedPayload>(INTAKE_CHANGED, (e) => handler(e.payload));

export const onReconcileFindingsChanged = (
  handler: (payload: ReconcileFindingsChangedPayload) => void,
): Promise<UnlistenFn> =>
  listenProject<ReconcileFindingsChangedPayload>(RECONCILE_FINDINGS_CHANGED, (e) => handler(e.payload));

export const onDriftChanged = (handler: (payload: DriftChangedPayload) => void): Promise<UnlistenFn> =>
  listenProject<DriftChangedPayload>(DRIFT_CHANGED, (e) => handler(e.payload));
