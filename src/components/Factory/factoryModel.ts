/**
 * The pure parts of the Factory region (`FRG-factory-region.md`): whether it is
 * shown, the component filter, the HLD line, and the spend line. Each function
 * reads the answers of the loaders and computes no order and no forecast.
 */
import type {
  FactoryItem,
  FactoryLevel,
  FactoryPauseReason,
  FactoryState,
  HldGaps,
  HldIndex,
  InboxKind,
  Spend,
} from "../../types";
import type { ReconcileFinding } from "../../types/reconcile";

/** FRG-FR-UJCR: the three autonomy levels, in the order of the control. */
export const LEVELS: readonly { level: FactoryLevel; label: string }[] = [
  { level: "step", label: "Step by step" },
  { level: "batch", label: "Batch" },
  { level: "next_gate", label: "Run to next gate" },
];

export const levelLabel = (level: FactoryLevel): string =>
  LEVELS.find((l) => l.level === level)?.label ?? level;

/** FRG-FR-PMVX: the project has at least one HLD file. */
export function hasHldFile(index: HldIndex | null): boolean {
  return !!index && index.files.some((file) => !file.missing);
}

/** FRG-FR-POKI: the source line of the header, or null with no HLD file. */
export function sourceLine(index: HldIndex | null, component: string | null): string | null {
  const files = filesOf(index, component).filter((f) => !f.missing);
  if (files.length === 0) return null;
  const features = files.reduce((n, f) => n + f.features.length, 0);
  if (files.length === 1) {
    const name = files[0].path.split("/").pop() ?? files[0].path;
    return `from ${name} · ${features} ${features === 1 ? "feature" : "features"}`;
  }
  return `${files.length} HLD files · ${features} features`;
}

/** The HLD files of one component, or all of them for Program. */
export function filesOf(index: HldIndex | null, component: string | null) {
  const files = index?.files ?? [];
  return component === null ? files : files.filter((f) => f.component === component);
}

/** FRG-FR-YHJH: the component of each HLD feature id. */
export function featureComponents(index: HldIndex | null): Map<string, string | null> {
  const map = new Map<string, string | null>();
  for (const file of index?.files ?? []) {
    for (const feature of file.features) {
      if (!map.has(feature.id)) map.set(feature.id, file.component);
    }
  }
  return map;
}

/**
 * FRG-FR-YHJH: whether an item that cites `featureIds` shows under
 * `component`. Program (null) shows each item. An item that cites no HLD
 * feature shows under Program alone.
 */
export function inComponent(
  featureIds: readonly string[],
  component: string | null,
  components: Map<string, string | null>,
): boolean {
  if (component === null) return true;
  return featureIds.some((id) => components.get(id) === component);
}

/** FRG-FR-LYUU: one step of the HLD line. */
export interface HldStep {
  key: "features" | "approved" | "change_requests" | "in_runs" | "to_merge" | "merged";
  label: string;
  count: number;
  /** FRG-FR-LJNN: the muted waiting line, or null where its count is zero. */
  waiting: string | null;
  /** FRG-FR-KQVD: one more line that is muted in each tone. */
  note?: string;
  /** FRG-FR-NNAN: the warning tone of the HLD features step. */
  warn: boolean;
}

const LEAF_KINDS = new Set(["task", "defect", "adhoc"]);

const countOf = (items: FactoryItem[], test: (item: FactoryItem) => boolean) =>
  items.reduce((n, item) => (test(item) ? n + 1 : n), 0);

const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;

/**
 * FRG-FR-LYUU / FRG-FR-LJNN / FRG-FR-NNAN: the six steps, from the answers of
 * `get_factory_state`, `load_hld_index`, and `load_hld_gaps`, for the items of
 * one component.
 *
 * FRG-FR-SHHG: `N with proof` counts the `awaiting_merge` items whose latest
 * run has the proof `attached`. `N to reconcile` counts the findings of
 * `list_reconcile_findings` that are not `in_sync`. A finding that names no
 * HLD feature counts under Program alone.
 */
export function hldSteps(
  state: FactoryState | null,
  index: HldIndex | null,
  gaps: HldGaps | null,
  component: string | null,
  findings: readonly ReconcileFinding[] | null = null,
): HldStep[] {
  const components = featureComponents(index);
  const items = (state?.items ?? []).filter((item) => inComponent(item.hld, component, components));
  const features = items.filter((item) => item.kind === "feature");
  const leaves = items.filter((item) => LEAF_KINDS.has(item.kind));
  // FRG-FR-WKSE: work that GitHub reports as done waits for no approval.
  const live = (item: FactoryItem) => item.status !== "dropped" && !item.deliveredOutside;

  const hldFeatures = filesOf(index, component).reduce((n, f) => n + f.features.length, 0);
  const shown = (id: string) => component === null || components.get(id) === component;
  const unplanned = (gaps?.unplanned ?? []).filter(shown).length;
  const changed = (gaps?.changedSincePlanned ?? []).filter((c) => shown(c.featureId)).length;
  const featureWaiting = [
    unplanned > 0 ? `${unplanned} not planned` : null,
    changed > 0 ? `${changed} changed` : null,
  ]
    .filter(Boolean)
    .join(" · ");

  // FRG-FR-KQVD: a specification with no HLD line is of no component.
  const offHldSpecs = component === null ? (gaps?.offHldSpecifications.length ?? 0) : 0;

  const featuresToApprove = countOf(features, (f) => live(f) && f.approval !== "approved");
  const withRequest = leaves.filter((item) => item.changeRequest !== null);
  const requestsToApprove = countOf(withRequest, (item) => live(item) && item.approval !== "approved");
  const asks = countOf(leaves, (item) => item.status === "awaiting_author");
  const failed = countOf(leaves, (item) => item.status === "failed");
  const inRuns = countOf(leaves, (item) =>
    item.status === "running" || item.status === "awaiting_author" || item.status === "failed",
  );
  const toMerge = leaves.filter((item) => item.status === "awaiting_merge");
  const withProof = countOf(toMerge, (item) => item.latestRun?.proof === "attached");
  const toReconcile = (findings ?? []).filter(
    (f) => f.kind !== "in_sync" && inComponent(f.featureId === null ? [] : [f.featureId], component, components),
  ).length;
  const runWaiting = [asks > 0 ? plural(asks, "ask", "asks") : null, failed > 0 ? `${failed} failed` : null]
    .filter(Boolean)
    .join(" · ");

  return [
    {
      key: "features",
      label: "HLD features",
      count: hldFeatures,
      waiting: featureWaiting || null,
      note: offHldSpecs > 0 ? `${plural(offHldSpecs, "spec", "specs")} not in the HLD` : undefined,
      warn: unplanned > 0 || changed > 0,
    },
    {
      key: "approved",
      label: "Approved",
      count: countOf(features, (f) => f.approval === "approved"),
      waiting: featuresToApprove > 0 ? `${featuresToApprove} to approve` : null,
      warn: false,
    },
    {
      key: "change_requests",
      label: "Change requests",
      count: withRequest.length,
      waiting: requestsToApprove > 0 ? `${requestsToApprove} to approve` : null,
      warn: false,
    },
    { key: "in_runs", label: "In runs", count: inRuns, waiting: runWaiting || null, warn: false },
    {
      key: "to_merge",
      label: "To merge",
      count: toMerge.length,
      waiting: withProof > 0 ? `${withProof} with proof` : null,
      warn: false,
    },
    {
      key: "merged",
      label: "Merged",
      count: countOf(leaves, (item) => item.status === "merged"),
      waiting: toReconcile > 0 ? `${toReconcile} to reconcile` : null,
      warn: false,
    },
  ];
}

/** FRG-FR-SMQR: the inbox kind that a step filters to, where it filters. */
export const STEP_INBOX_KIND: Partial<Record<HldStep["key"], InboxKind>> = {
  approved: "feature",
  change_requests: "change_request",
  to_merge: "merge",
};

/** FRG-FR-SYJN: who paused new runs, in words. */
export function pausedBy(reason: FactoryPauseReason): string {
  switch (reason) {
    case "author":
      return "you";
    case "agent":
      return "the Factory Floor";
    case "cost_gate":
      return "the cost limit";
    case "failure":
      return "a failed run";
  }
}

/** A money amount in US dollars. */
export const formatMoney = (amount: number): string => `$${amount.toFixed(2)}`;

/** A token count, short. */
export function formatTokens(tokens: number): string {
  if (tokens >= 1_000_000) return `${(tokens / 1_000_000).toFixed(1)}M tokens`;
  if (tokens >= 1_000) return `${(tokens / 1_000).toFixed(1)}k tokens`;
  return `${tokens} tokens`;
}

/**
 * FRG-FR-DZQO: money where the answer has money, else tokens, then `of
 * <limit>` where a limit is set. The limit is said in the same unit where it
 * has one, else in the unit it has.
 */
export function spendAmount(spend: Spend): string {
  const tokens = spend.tokens.input + spend.tokens.output;
  const byMoney = spend.money !== null;
  const shown = byMoney ? formatMoney(spend.money as number) : formatTokens(tokens);
  const limit = spend.limit;
  if (!limit) return shown;
  const limitText =
    byMoney && limit.money !== null
      ? formatMoney(limit.money)
      : !byMoney && limit.tokens !== null
        ? formatTokens(limit.tokens)
        : limit.money !== null
          ? formatMoney(limit.money)
          : limit.tokens !== null
            ? formatTokens(limit.tokens)
            : null;
  return limitText ? `${shown} of ${limitText}` : shown;
}

/** FRG-FR-QKQU: the tooltip of the spend line. No forecast, no estimate. */
export function spendTooltip(spend: Spend): string {
  const tokens = spend.tokens.input + spend.tokens.output;
  return [
    `${tokens} tokens (${spend.tokens.input} in, ${spend.tokens.output} out)`,
    spend.money !== null ? `${formatMoney(spend.money)} reported` : "no money reported",
    `${spend.runs} ${spend.runs === 1 ? "run" : "runs"}`,
    `${spend.runsWithoutMoney} without money from the vendor`,
  ].join(" · ");
}

/** The age of an instant, short: `4 min`, `3 h`, `2 d`. */
export function ageOf(since: string, now: Date): string {
  const at = new Date(since).getTime();
  if (Number.isNaN(at)) return "";
  const minutes = Math.max(0, Math.floor((now.getTime() - at) / 60_000));
  if (minutes < 60) return `${minutes} min`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${hours} h`;
  return `${Math.floor(hours / 24)} d`;
}
