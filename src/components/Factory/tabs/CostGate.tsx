/**
 * The cost-gate banner of the run tab (`FRT-factory-run-tab.md` FRT-FR-HQHM,
 * FRT-FR-RITP, FRT-FR-LXBY): the scope whose spend reached its limit, the
 * spend, the limit, and the runs in flight that continue. **Keep paused**
 * collapses the banner for this tab. **Raise limit…** asks for a new money
 * limit, a new token limit, or both; after a raise that clears the gate, the
 * banner offers **Resume new runs**.
 */
import { useState } from "react";

import * as api from "../../../api";
import { logInfo, logWarn } from "../../../logging";
import { factoryErrorCode } from "../../../state/factoryErrors";
import { showFactoryDone, showFactoryRefusal } from "../../../state/factoryToasts";
import type { FactoryPause, Spend, SpendScope } from "../../../types";
import { costGateLine } from "./frtModel";

/** A positive number of a field, or null where the field is empty. Undefined where it is not valid. */
function positive(text: string): number | null | undefined {
  if (text.trim() === "") return null;
  const n = Number(text);
  return Number.isFinite(n) && n > 0 ? n : undefined;
}

export function CostGate({
  scope,
  scopeName,
  spend,
  inFlight,
  paused,
  runId,
  onChanged,
}: {
  scope: SpendScope;
  scopeName: string;
  /** The spend of the scope, or null where no scope reached its limit. */
  spend: Spend | null;
  inFlight: number;
  paused: FactoryPause | null;
  runId: string;
  onChanged: () => void;
}) {
  const [collapsed, setCollapsed] = useState(false);
  const [raising, setRaising] = useState(false);
  const [money, setMoney] = useState("");
  const [tokens, setTokens] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [cleared, setCleared] = useState(false);
  const [busy, setBusy] = useState(false);

  const reached = spend?.reached === true;
  // FRT-FR-LXBY: after a raise that clears the gate, Resume new runs while new runs stay paused by the gate.
  const offerResume = cleared && !reached && paused?.reason === "cost_gate";
  if ((!reached && !offerResume) || collapsed) return null;

  const raise = async () => {
    const m = positive(money);
    const t = positive(tokens);
    if (m === undefined || t === undefined || (m === null && t === null)) {
      setError("Give a money limit, a token limit, or both, each above zero.");
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const next = await api.setFactoryLimit(scope, { money: m, tokens: t });
      logInfo(["frontend"], "factory limit raised", { runId, scope: scope.kind, cleared: !next.reached });
      showFactoryDone("Limit raised");
      setRaising(false);
      setCleared(!next.reached);
      onChanged();
    } catch (e) {
      logWarn(["frontend"], "factory limit refused", { runId, scope: scope.kind, code: factoryErrorCode(e) });
      showFactoryRefusal("Limit not changed", e);
    } finally {
      setBusy(false);
    }
  };

  const resume = async () => {
    setBusy(true);
    try {
      await api.resumeFactory();
      logInfo(["frontend"], "factory resumed from the cost gate", { runId, outcome: "resumed" });
      showFactoryDone("New runs resumed");
      setCleared(false);
      onChanged();
    } catch (e) {
      logWarn(["frontend"], "factory resume refused", { runId, code: factoryErrorCode(e) });
      showFactoryRefusal("New runs not resumed", e);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="fac-gate" role="status" data-testid="frt-cost-gate">
      <p className="fac-gate__line">
        {reached && spend ? costGateLine(spend, scopeName, inFlight) : `The limit of ${scopeName} is raised. New runs are still paused.`}
      </p>
      {raising ? (
        <div className="fac-gate__form">
          <label className="fac-gate__field">
            Money limit, USD
            <input className="input input--sm" inputMode="decimal" value={money} onChange={(e) => setMoney(e.target.value)} />
          </label>
          <label className="fac-gate__field">
            Token limit
            <input className="input input--sm" inputMode="numeric" value={tokens} onChange={(e) => setTokens(e.target.value)} />
          </label>
          {error && (
            <span className="fac-gate__error" role="alert">
              {error}
            </span>
          )}
          <button type="button" className="btn btn--ghost btn--sm" onClick={() => setRaising(false)}>
            Cancel
          </button>
          <button type="button" className="btn btn--primary btn--sm" disabled={busy} onClick={() => void raise()}>
            Set limit
          </button>
        </div>
      ) : (
        <div className="fac-gate__actions">
          {offerResume ? (
            <button type="button" className="btn btn--primary btn--sm" disabled={busy} onClick={() => void resume()}>
              Resume new runs
            </button>
          ) : (
            <>
              <button type="button" className="btn btn--sm" onClick={() => setCollapsed(true)}>
                Keep paused
              </button>
              <button
                type="button"
                className="btn btn--primary btn--sm"
                onClick={() => {
                  setMoney(spend?.limit?.money != null ? String(spend.limit.money) : "");
                  setTokens(spend?.limit?.tokens != null ? String(spend.limit.tokens) : "");
                  setRaising(true);
                }}
              >
                Raise limit…
              </button>
            </>
          )}
        </div>
      )}
    </div>
  );
}
