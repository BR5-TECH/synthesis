/**
 * The fact cells of the Go window (`BTD-batch-decision.md` BTD-FR-YTRB to
 * BTD-FR-PLJR): the spend, its limit, the concurrency, and the pass budget.
 * Every number is one that the backend reported.
 */
import { useCallback } from "react";

import * as api from "../../api";
import type { GraduationCapacity, Spend, SpendScope } from "../../types";
import { formatMoney, formatTokens } from "./factoryModel";
import { useFactoryLoad } from "./useFactoryLoad";

export interface GoFacts {
  /** The name of the spend scope in words. */
  scopeName: string;
  spend: Spend | null;
  capacity: GraduationCapacity | null;
  passBudget: number;
}

/** BTD-FR-PLJR / BTD-FR-ICUG: the facts are read again on each change of the Factory. */
export function useGoFacts(milestone: string | null, scopeName: string): GoFacts {
  const capacity = useFactoryLoad("graduation_capacity", api.getGraduationCapacity, { enabled: true, events: ["factory"] });
  const config = useFactoryLoad("project_config", api.loadProjectConfig, { enabled: true, events: ["factory"] });
  const loadSpend = useCallback(() => {
    const scope: SpendScope | null = milestone ? { kind: "milestone", itemId: milestone } : null;
    return scope ? api.loadFactorySpend(scope) : Promise.reject("no_scope");
  }, [milestone]);
  const spend = useFactoryLoad("batch_spend", loadSpend, { enabled: milestone !== null, key: milestone ?? "", events: ["factory"] });
  return { scopeName, spend: spend.data, capacity: capacity.data, passBudget: config.data?.graduationPassBudget ?? 2 };
}

/** BTD-FR-YTRB / BTD-FR-ONVV: the spend cell. */
function spendCell(spend: Spend | null): { value: string; sub: string } {
  if (!spend) return { value: "not read", sub: "" };
  const tokens = spend.tokens.input + spend.tokens.output;
  const runs = `${spend.runs} ${spend.runs === 1 ? "run" : "runs"}`;
  const tokensOnly =
    spend.runsWithoutMoney > 0
      ? ` · ${spend.runsWithoutMoney} ${spend.runsWithoutMoney === 1 ? "run counts" : "runs count"} in tokens alone`
      : "";
  if (spend.money !== null) return { value: formatMoney(spend.money), sub: `${formatTokens(tokens)} · ${runs}${tokensOnly}` };
  return { value: formatTokens(tokens), sub: `${runs}${tokensOnly}` };
}

function limitCell(spend: Spend | null): string {
  const limit = spend?.limit ?? null;
  if (!limit) return "no limit";
  return [limit.money !== null ? formatMoney(limit.money) : null, limit.tokens !== null ? formatTokens(limit.tokens) : null]
    .filter((p): p is string => p !== null)
    .join(" · ");
}

export function GoFactCells({ facts }: { facts: GoFacts }) {
  const { scopeName, spend, capacity, passBudget } = facts;
  const spent = spendCell(spend);
  const limit = capacity?.limit ?? null;
  return (
    <div className="fac-btd__facts">
      <div className="dash-widget fac-btd__fact" data-testid="btd-spend">
        <span className="t-eyebrow">Spent · {scopeName}</span>
        <span className="fac-btd__value">{spent.value}</span>
        <span className="fac-btd__sub">{spent.sub}</span>
      </div>
      <div className="dash-widget fac-btd__fact" data-testid="btd-limit">
        <span className="t-eyebrow">Limit · {scopeName}</span>
        <span className="fac-btd__value">{limitCell(spend)}</span>
        <span className="fac-btd__sub">new runs pause at it</span>
      </div>
      <div className="dash-widget fac-btd__fact" data-testid="btd-concurrency">
        <span className="t-eyebrow">Concurrency</span>
        <span className="fac-btd__value">{limit === null ? "not read" : limit === "unlimited" ? "unlimited" : `${limit} parallel`}</span>
        <span className="fac-btd__sub">{capacity ? `${capacity.inUse} ${capacity.inUse === 1 ? "slot" : "slots"} in use` : ""}</span>
      </div>
      <div className="dash-widget fac-btd__fact" data-testid="btd-pass-budget">
        <span className="t-eyebrow">Pass budget</span>
        <span className="fac-btd__value">{passBudget} each</span>
        <span className="fac-btd__sub">then it asks you</span>
      </div>
    </div>
  );
}
