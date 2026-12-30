/*
 * Delivery source stand-in (DSR-delivery-source.md), for UI auditing only.
 *
 * The delivery is the plan of the project (DSR-FR-KKTH), which has the text of the
 * seeded `flows/release.flow.md` ("Payments v2"), until the Delivery section of
 * Project settings changes the source. The milestones
 * are the plan's two milestones, Beta (2027-03-31) and GA (2027-06-30), with
 * the leaf counts the fixed leaf states of `mock-flow-plan.ts` give, and one
 * undated milestone so the No date group of the Dashboard can be seen.
 *
 * Flags: `?deliveryNone` starts with no delivery, `?deliveryStale` marks the
 * milestones answer (and the GitHub plan) stale, `?deliveryFails` refuses the
 * milestones read, `?deliveryGithub` starts with the GitHub Project "Roadmap"
 * as the source (see `mock-github-plan.ts`), and `?deliveryPublishFails` makes
 * the first Publish to GitHub stop after one created issue. `?deliveryUndated`
 * removes the due date of every milestone, and `?deliveryPastDue` moves the
 * due date of Beta before today.
 *
 * `?deliveryPlanMissing` starts with no plan file. `?deliveryPlanMoved` tells the
 * move of the plan of an older version. Publish to GitHub makes GitHub the source;
 * Move the plan into the project makes the plan file the source.
 */

import { NOT_HANDLED } from "./mock-github-polling";
import { LARGE_PLAN } from "./mock-large-plan";
import { GITHUB_PROJECT, applyGithubEdit, githubIssueRead, githubPlanAnswer, githubPlanBody } from "./mock-github-plan";

const FLOW_ID = "flows/release.flow.md";
export const PLAN_ID = ".synthesis/plan.flow";

const flag = (name: string) => new URLSearchParams(location.search).has(name);

type Settings = {
  source: { kind: "automatic" } | { kind: "github" } | { kind: "file"; importFrom?: string; oldFile?: string };
  createTypes: { epic: string; feature: string; task: string; defect: string };
  readEntries: { type: string; kind: string }[];
  untyped: string | null;
};

let settings: Settings = {
  source: flag("deliveryNone")
    ? { kind: "automatic" }
    : flag("deliveryGithub")
      ? { kind: "github" }
      : { kind: "file" },
  createTypes: { epic: "Epic", feature: "Feature", task: "Task", defect: "Bug" },
  readEntries: [{ type: "Spike", kind: "task" }],
  untyped: null,
};

/** Whether the project has a plan file. */
let hasPlan = !flag("deliveryPlanMissing");
let planNotice = flag("deliveryPlanMoved") ? { from: "plans/delivery.flow", differs: false } : null;
/** A GitHub Project is selected once `?deliveryGithub` or a publish chose one. */
let githubSelected = flag("deliveryGithub");
let publishAttempts = 0;

const githubSource = () => ({
  kind: "github",
  project: GITHUB_PROJECT,
  repository: { host: "github.com", owner: "acme", name: "platform" },
  // MDL-FR-WAOZ: `?deliveryGithubUnchecked` gives the state after a restart, which the lens loads too.
  configuration: {
    state: flag("deliveryGithubUnchecked") ? "unchecked" : "valid",
    errorCode: null,
    error: null,
    missingStatus: null,
    projectTitle: GITHUB_PROJECT.title,
  },
});

/** DSR-FR-AECK: Automatic resolves to the selected GitHub Project, or to none. */
function resolvedSource(): any {
  switch (settings.source.kind) {
    case "file":
      return hasPlan
        ? { kind: "file", flowId: PLAN_ID, path: PLAN_ID }
        : { kind: "none", reason: "delivery_file_missing", flowId: PLAN_ID };
    case "github":
      return githubSelected ? githubSource() : { kind: "none", reason: "github_project_unset", flowId: null };
    default:
      return githubSelected ? githubSource() : { kind: "none", reason: "no_source", flowId: null };
  }
}

/** FOR-FR-NVRM: whether the plan is on GitHub, the only source that takes a published task. */
export function deliveryIsGithub(): boolean {
  return resolvedSource().kind === "github";
}

const counts = (notStarted: number, written: number, inProgress: number, done: number, dropped = 0) => ({
  notStarted,
  written,
  inProgress,
  done,
  dropped,
});

/** DSR-FR-FQZD: the plan's milestones, in the order of FLO-FR-PLUZ. */
const MILESTONES = [
  {
    itemId: "m1",
    name: "Beta",
    due: "2027-03-31",
    state: "in_progress",
    leafCounts: counts(4, 3, 1, 0),
    blockedLeaves: 4,
    current: true,
    release: "R1 Payments",
  },
  {
    itemId: "m2",
    name: "GA",
    due: "2027-06-30",
    state: "in_progress",
    leafCounts: counts(0, 1, 0, 0),
    blockedLeaves: 1,
    current: false,
    release: "R1 Payments",
  },
  {
    itemId: "m3",
    name: "v2.1",
    due: null,
    state: "not_started",
    leafCounts: counts(0, 0, 0, 0),
    blockedLeaves: 0,
    current: false,
    release: "R2 Growth",
  },
];

// `?largeplan`: finished milestones before Beta, and later ones after v2.1.
MILESTONES.unshift(...(LARGE_PLAN.before as typeof MILESTONES));
MILESTONES.push(...(LARGE_PLAN.after as typeof MILESTONES));

/** DSR-FR-NFFP / DSR-FR-CPYM: the checks the backend makes on a write. */
function refusal(next: Settings): { code: string; message: string } | null {
  if (next.source.kind === "file" && (next.source.importFrom ?? FLOW_ID) !== FLOW_ID) {
    return { code: "not_a_flow", message: "The chosen file is not a Flow file of this project." };
  }
  const creates = Object.values(next.createTypes);
  const reads = next.readEntries.map((e) => e.type);
  const names = [...creates, ...reads];
  if (names.some((n) => n.trim() === "") || new Set(names).size !== names.length) {
    return {
      code: "invalid_delivery_settings",
      message: "Each Type name must not be empty, and one Type can map to one kind only.",
    };
  }
  return null;
}

function fire(name: string, payload: unknown) {
  queueMicrotask(() => {
    const emit = (globalThis as Record<string, unknown>).__fireBusEvent as
      | ((n: string, p?: unknown) => void)
      | undefined;
    emit?.(name, payload);
  });
}

/**
 * The commands of the delivery source and of the GitHub plan; NOT_HANDLED for
 * every other one. `writeBody` stores the body of a file an export writes.
 */
export function deliveryInvoke(
  cmd: string,
  a: Record<string, unknown>,
  writeBody?: (path: string, body: string) => void,
): unknown {
  switch (cmd) {
    case "load_github_delivery_plan":
      if (resolvedSource().kind !== "github") {
        return Promise.reject({ code: "not_github_source", message: "The delivery source is not GitHub." });
      }
      return githubPlanAnswer(settings);
    case "read_github_plan_issue":
      return githubIssueRead(Number(a.number));
    case "apply_github_delivery_edit": {
      // A wait, so the saving state shows.
      return new Promise((resolve, reject) => {
        setTimeout(() => {
          const refused = applyGithubEdit(a.edit, a.seen as { value: string | null } | undefined);
          if (refused) reject(refused);
          else resolve(githubPlanAnswer(settings));
        }, 400);
      });
    }
    case "publish_delivery_to_github": {
      if (resolvedSource().kind !== "file") {
        return Promise.reject({ code: "not_file_source", message: "The delivery source is not a Flow file." });
      }
      publishAttempts += 1;
      if (flag("deliveryPublishFails") && publishAttempts === 1) {
        return Promise.reject({
          code: "request_failed",
          message: "GitHub refused to create the milestone GA.",
          createdUrls: ["https://github.com/acme/platform/milestone/3"],
        });
      }
      githubSelected = true;
      settings = { ...settings, source: { kind: "github" } };
      fire("delivery-source-changed", resolvedSource());
      return { milestones: 2, issues: 14, relations: 4, createdUrls: [] };
    }
    case "export_delivery_to_file": {
      if (resolvedSource().kind !== "github") {
        return Promise.reject({ code: "not_github_source", message: "The delivery source is not GitHub." });
      }
      hasPlan = true;
      writeBody?.(PLAN_ID, githubPlanBody());
      settings = { ...settings, source: { kind: "file" } };
      fire("delivery-source-changed", resolvedSource());
      return { flowId: PLAN_ID, path: PLAN_ID };
    }
    case "get_delivery_settings":
      return structuredClone(settings);
    case "set_delivery_settings": {
      const next = a.settings as Settings;
      const refused = refusal(next);
      if (refused) return Promise.reject(refused);
      settings = structuredClone(next);
      if (settings.source.kind === "file") {
        hasPlan = true;
        settings.source = { kind: "file" };
      }
      // DSR-FR-EGFF: each stored change emits the resolved source.
      fire("delivery-source-changed", resolvedSource());
      return structuredClone(settings);
    }
    case "take_delivery_plan_notice": {
      const notice = planNotice;
      planNotice = null;
      return notice;
    }
    case "get_delivery_source":
      return resolvedSource();
    case "load_delivery_milestones": {
      const source = resolvedSource();
      if (source.kind === "none") {
        return { source, planName: null, milestones: [], readAt: null, stale: false };
      }
      if (flag("deliveryFails")) {
        return Promise.reject({ code: "flow_invalid", message: "The delivery Flow file is not valid." });
      }
      return {
        source,
        planName: "Payments v2",
        // DSR-FR-RRDA: each release once, in the order of its first milestone.
        releases: ["R1 Payments", "R2 Growth"],
        // `?deliveryUndated`: no milestone has a due date (DSH-FR-NZXN).
        // `?deliveryPastDue`: Beta is past due, so its card holds every line.
        milestones: flag("deliveryUndated")
          ? MILESTONES.map((m) => ({ ...m, due: null }))
          : flag("deliveryPastDue")
            ? MILESTONES.map((m) => (m.itemId === "m1" ? { ...m, due: "2026-09-30" } : m))
            : MILESTONES,
        readAt: flag("deliveryStale") ? new Date(Date.now() - 20 * 60_000).toISOString() : null,
        stale: flag("deliveryStale"),
      };
    }
    default:
      return NOT_HANDLED;
  }
}
