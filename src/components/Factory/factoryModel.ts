/**
 * The pure parts that the Factory surfaces share: the autonomy levels, the
 * component filter, and the words of a pause, a spend, and an age
 * (`PRL-project-line.md`). Each function reads the answers of the loaders and
 * computes no order and no forecast.
 */
import { readDefaultAgentName } from "../../state/defaultAgentName";
import type { FactoryLevel, FactoryPauseReason, HldIndex, Spend } from "../../types";
import { linkedNames, normalizedName } from "../../state/hldLinks";

/** PRL-FR-UJCR: the three autonomy levels, in the order of the control. */
export const LEVELS: readonly { level: FactoryLevel; label: string }[] = [
  { level: "step", label: "Step by step" },
  { level: "batch", label: "Batch" },
  { level: "next_gate", label: "Run to next gate" },
];

export const levelLabel = (level: FactoryLevel): string =>
  LEVELS.find((l) => l.level === level)?.label ?? level;

/** PRL-FR-YHJH: the component of each HLD part name. */
export function featureComponents(index: HldIndex | null): Map<string, string | null> {
  const map = new Map<string, string | null>();
  for (const file of index?.files ?? []) {
    for (const part of file.parts) {
      const name = normalizedName(part.key);
      if (!map.has(name)) map.set(name, file.component);
    }
  }
  return map;
}

/**
 * PRL-FR-YHJH: whether an item with the link entries `entries` shows under
 * `component`. Program (null) shows each item. An item that links no HLD part
 * shows under Program alone.
 */
export function inComponent(
  entries: readonly string[],
  component: string | null,
  components: Map<string, string | null>,
): boolean {
  if (component === null) return true;
  return linkedNames(entries).some((name) => components.get(normalizedName(name)) === component);
}

/** PRL-FR-SYJN: who paused new runs, in words. */
export function pausedBy(reason: FactoryPauseReason): string {
  switch (reason) {
    case "author":
      return "you";
    case "agent":
      return readDefaultAgentName();
    case "cost_gate":
      return "the limit";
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
 * PRL-FR-DZQO: money where the answer has money, else tokens, then `of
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

/** PRL-FR-QKQU: the tooltip of the spend line. No forecast, no estimate. */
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
