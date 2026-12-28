/**
 * The shapes of the Factory intake (`specifications/core/FIN-factory-intake.md`).
 * Field names are camelCase, as the backend serializes them.
 */
import type { FactoryItemStatus } from "./factory";

/** FIN-FR-VEAF. */
export type RequestState =
  | "in_work"
  | "failed"
  | "needs_answers"
  | "waits_for_go"
  | "planned"
  | "done"
  | "declined"
  | "answered";

/** FIN-FR-UFOZ: one piece of work that the request made or changed. */
export interface RequestWork {
  kind: "feature" | "task" | "defect" | "change";
  id: string;
  title: string;
  /** `no_task` is a task that is not in the plan yet. */
  status: FactoryItemStatus | "no_task";
  pullRequest: { url: string; state: "open" | "merged" | "closed" } | null;
}

/** FIN contract surface: `RequestView`, with the fields that the request tab shows. */
export interface IntakeRequest {
  id: string;
  title: string;
  text: string;
  links: string[];
  source: { kind: "external_agent"; connectionId: string; name: string };
  createdAt: string;
  discussionId: string;
  state: RequestState;
  /** The code of the cause, where the state is `failed`. */
  failure: string | null;
  work: RequestWork[];
}

/** The payload of `"intake changed"`. */
export interface IntakeChangedPayload {
  requestId: string;
}
