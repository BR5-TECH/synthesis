/**
 * What the shell gives the Delivery lens (`MDL-map-delivery-lens.md`) beside
 * the map session: the Flow sessions, the claim flow of the Ready issues
 * section, and the routes of the shell.
 */
import type { GithubPollingController } from "../../hooks/useGithubPolling";
import type { FlowSessionStore } from "../../state/flowSessions";
import type { CreatedTaskOutcome } from "../Flow";

export interface DeliveryHost {
  /** MDL-FR-VLQJ / FLO-FR-30: the store the delivery's Flow file is edited in. */
  flows: FlowSessionStore;
  /**
   * MDL-FR-QEXS / MDL-FR-UKGH / MDL-FR-JRGK: the polling view, and the claim
   * flow of GIT-FR-NQTZ and GIT-FR-FTHT.
   */
  claims?: GithubPollingController | null;
  /** MDL-FR-XMQU / MDL-FR-WAOZ: open a section of Project settings. */
  onOpenProjectSettings?: (section: "delivery" | "github-polling" | "project") => void;
  /** MDL-FR-DHHW / LIB-FR-18: reveal the Flow file in the Project panel, and open no tab. */
  onRevealInProject?: (artifactId: string) => void;
  /** FLO-FR-NRBV / NAW-FR-03: create the task of a plan item. */
  onCreateTask?: (name: string) => Promise<CreatedTaskOutcome>;
  /** FLO-FR-NRBV: open the task that a plan item just created. */
  onOpenTask?: (task: { id: string; name: string }) => void;
  /** FLO-FR-QZUR: open a linked task. */
  onOpenTaskById?: (taskId: string) => void;
}
