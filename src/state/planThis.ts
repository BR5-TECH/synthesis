/**
 * **Plan this** (`HLE-hld-editor.md` HLE-FR-TVLF, HLE-FR-HQYT, HLE-FR-VAGT):
 * from a text to one package. It posts one request of the author to the
 * planning agent, and shows the discussion that answers it.
 */
import { logInfo } from "../logging";
import type { FactoryDiscussionTarget } from "../types";
import { postAndOpen, requestFactoryPost } from "./factoryPosts";
import { openFactoryTab, openRoadmapProposal, roadmapTarget } from "./factoryTabs";

/** HLE-FR-VAGT: what each request asks for. */
const ASK_NEW =
  "Answer with one package: the feature, its tasks, and their order. Ask me only what the HLD, the specifications, and the plan do not answer.";
const ASK_FEATURE =
  "Propose its tasks and their order in one proposal. Ask me only what the HLD, the specifications, and the plan do not answer.";

const quote = (text: string) =>
  text
    .trim()
    .split("\n")
    .map((line) => `> ${line}`)
    .join("\n");

/** HLE-FR-HQYT: a feature that is in the plan is planned in its own discussion. */
export function planFeature(itemId: string, name: string, about?: string, source?: string): void {
  logInfo(["frontend"], "plan this requested", { from: "feature" });
  const target: FactoryDiscussionTarget = { kind: "factory", surface: "feature", subject: itemId };
  const text = [`Plan the feature ${name}.`, source, about?.trim() ? quote(about) : null, ASK_FEATURE]
    .filter(Boolean)
    .join("\n\n");
  requestFactoryPost(target, text);
  openFactoryTab({ kind: "plan_feature", itemId });
}

/** What **Plan this** starts from, outside a feature of the plan. */
export type PlanSource =
  | { kind: "hld"; path: string; part: string | null; text: string }
  | { kind: "note"; text: string }
  | { kind: "task"; taskId: string; name: string };

/** HLE-FR-VAGT, NTS-FR-CERX, DRP-FR-DFGI: the words of the request. */
export function planRequest(source: PlanSource): string {
  switch (source.kind) {
    case "hld": {
      // HLE-FR-VAGT: the file, the part by its name, and the selected text.
      const about = source.part
        ? `Plan the HLD part "${source.part}" of ${source.path}.`
        : `Plan this text of ${source.path}:`;
      return [about, source.text.trim() ? quote(source.text) : null, ASK_NEW].filter(Boolean).join("\n\n");
    }
    case "note":
      return ["Plan this note:", quote(source.text), ASK_NEW].join("\n\n");
    case "task":
      return [`Plan the task "${source.name}" (id ${source.taskId}). Read its text first.`, ASK_NEW].join("\n\n");
  }
}

/** HLE-FR-TVLF: post the request to the roadmap discussion, and show it. */
export async function planThis(source: PlanSource): Promise<boolean> {
  logInfo(["frontend"], "plan this requested", { from: source.kind });
  return postAndOpen(roadmapTarget(null), planRequest(source), () => openRoadmapProposal(null));
}
