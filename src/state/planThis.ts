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
  "Answer with one package: the feature, its change requests, and their order. Ask me only what the HLD, the specifications, and the plan do not answer.";
const ASK_FEATURE =
  "Propose its change requests and their order in one proposal. Ask me only what the HLD, the specifications, and the plan do not answer.";

const quote = (text: string) =>
  text
    .trim()
    .split("\n")
    .map((line) => `> ${line}`)
    .join("\n");

/** HLE-FR-HQYT: a feature that is in the plan is planned in its own discussion. */
export function planFeature(itemId: string, name: string, about?: string): void {
  logInfo(["frontend"], "plan this requested", { from: "feature" });
  const target: FactoryDiscussionTarget = { kind: "factory", surface: "feature", subject: itemId };
  const text = [`Plan the feature ${name}.`, about ? quote(about) : null, ASK_FEATURE].filter(Boolean).join("\n\n");
  requestFactoryPost(target, text);
  openFactoryTab({ kind: "plan_feature", itemId });
}

/** What **Plan this** starts from, outside a feature of the plan. */
export type PlanSource =
  | { kind: "hld"; path: string; featureId: string | null; text: string }
  | { kind: "note"; text: string }
  | { kind: "draft"; draftId: string; name: string };

/** HLE-FR-VAGT, NTS-FR-CERX, DRP-FR-DFGI: the words of the request. */
export function planRequest(source: PlanSource): string {
  switch (source.kind) {
    case "hld": {
      const about = source.featureId
        ? `Plan this part of the HLD feature ${source.featureId} (${source.path}):`
        : `Plan this new text of ${source.path}. It is in no HLD feature yet, so say where it belongs in the HLD:`;
      return [about, quote(source.text), ASK_NEW].join("\n\n");
    }
    case "note":
      return ["Plan this note:", quote(source.text), ASK_NEW].join("\n\n");
    case "draft":
      return [`Plan the change "${source.name}" (id ${source.draftId}). Read its prompt first.`, ASK_NEW].join("\n\n");
  }
}

/** HLE-FR-TVLF: post the request to the roadmap discussion, and show it. */
export async function planThis(source: PlanSource): Promise<boolean> {
  logInfo(["frontend"], "plan this requested", { from: source.kind });
  return postAndOpen(roadmapTarget(null), planRequest(source), () => openRoadmapProposal(null));
}
