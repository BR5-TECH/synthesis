/**
 * The spend and the limit (`PRL-project-line.md` PRL-FR-DZQO, PRL-FR-QKQU,
 * PRL-FR-DEIV, PRL-FR-ASPK): what the current milestone and the project spent,
 * and the money and the token limit of that milestone, or of its release.
 *
 * The dialog shows the stored limit of the chosen scope, read through
 * `load_factory_spend`. **Save** and **Clear limit** invoke
 * `set_factory_limit`. A refusal stays in the dialog. Setting a limit adds no
 * gate and changes no approval: the dialog writes the limit and nothing else.
 */
import { useEffect, useState } from "react";

import * as api from "../../../api";
import { logInfo, logWarn } from "../../../logging";
import { factoryErrorCode, factoryErrorMessage } from "../../../state/factoryErrors";
import { showFactoryDone } from "../../../state/factoryToasts";
import type { Spend, SpendLimit, SpendScope } from "../../../types";
import type { DecisionContext } from "../../../types/conversation";
import { Modal } from "../../DraftsPanelParts";
import { formatMoney, spendAmount } from "../../Factory/factoryModel";

/** The current milestone, with its release. */
export interface LimitMilestone {
  itemId: string;
  name: string;
  release: string | null;
}

type ScopeChoice = "milestone" | "release";

/** PRL-FR-DEIV: the stored limit in words. */
export function limitWords(limit: SpendLimit | null): string {
  if (!limit || (limit.money === null && limit.tokens === null)) return "No limit is set.";
  const parts = [
    ...(limit.money !== null ? [formatMoney(limit.money)] : []),
    // The exact count, so the author reads the value the field holds.
    ...(limit.tokens !== null ? [`${limit.tokens.toLocaleString("en-US")} tokens`] : []),
  ];
  return `The limit is ${parts.join(" and ")}.`;
}

/** PRL-FR-DZQO / PRL-FR-QKQU: the spend, the runs, and the runs that report no money. */
export function spendWords(spend: Spend | null): string {
  if (!spend) return "Reading…";
  const runs = `${spend.runs} ${spend.runs === 1 ? "run" : "runs"}`;
  const silent = spend.runsWithoutMoney > 0 ? `, ${spend.runsWithoutMoney} report tokens alone` : "";
  return `${spendAmount(spend)} in ${runs}${silent}`;
}

/** PRL-FR-DEIV: an empty field sets no limit in that unit. */
function fieldValue(text: string): number | null {
  const trimmed = text.trim();
  return trimmed === "" ? null : Number(trimmed);
}

const fieldText = (value: number | null | undefined) => (value === null || value === undefined ? "" : String(value));

export function SpendDialog({
  milestone,
  decidedAt,
  onClose,
  onSaved,
  returnFocus,
}: {
  /** The current milestone, or null where the plan has none. */
  milestone: LimitMilestone | null;
  /** DCC-FR-JRZT: where the author decides, for a dialog that a card opened. */
  decidedAt?: DecisionContext;
  onClose: () => void;
  /** PRL-FR-ASPK: the line reads again. */
  onSaved: () => void;
  returnFocus?: HTMLElement | null;
}) {
  const [choice, setChoice] = useState<ScopeChoice>("milestone");
  const [stored, setStored] = useState<{ limit: SpendLimit | null } | null>(null);
  const [spent, setSpent] = useState<Spend | null>(null);
  const [project, setProject] = useState<Spend | null>(null);
  const [readError, setReadError] = useState<string | null>(null);
  const [money, setMoney] = useState("");
  const [tokens, setTokens] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const scope: SpendScope | null = !milestone
    ? null
    : choice === "release" && milestone.release !== null
      ? { kind: "release", name: milestone.release }
      : { kind: "milestone", itemId: milestone.itemId };
  const scopeKey = scope ? (scope.kind === "release" ? `r:${scope.name}` : `m:${milestone?.itemId}`) : "";

  // PRL-FR-DEIV: the dialog shows the stored limit of the chosen scope.
  useEffect(() => {
    if (!scope) return;
    let live = true;
    setStored(null);
    setSpent(null);
    setReadError(null);
    setError(null);
    // The fields of the scope before never go to this scope.
    setMoney("");
    setTokens("");
    api.loadFactorySpend(scope).then(
      (spend) => {
        if (!live) return;
        setStored({ limit: spend.limit });
        setSpent(spend);
        setMoney(fieldText(spend.limit?.money));
        setTokens(fieldText(spend.limit?.tokens));
      },
      (e: unknown) => {
        if (!live) return;
        logWarn(["frontend"], "factory limit read failed", { scope: scope.kind, code: factoryErrorCode(e) });
        setReadError(`The stored limit could not be read. ${factoryErrorMessage(e)}`);
      },
    );
    return () => {
      live = false;
    };
    // The key names the scope.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [scopeKey]);

  // PRL-FR-DZQO: the spend of the whole project. The dialog works without it.
  useEffect(() => {
    let live = true;
    api.loadFactorySpend({ kind: "project" }).then(
      (spend) => live && setProject(spend),
      (e: unknown) => logWarn(["frontend"], "project spend read failed", { code: factoryErrorCode(e) }),
    );
    return () => {
      live = false;
    };
  }, []);

  const write = async (limit: SpendLimit | null) => {
    if (!scope || busy) return;
    setBusy(true);
    setError(null);
    const fields = { scope: scope.kind, clear: limit === null };
    try {
      await api.setFactoryLimit(scope, limit, decidedAt);
      logInfo(["frontend"], "factory limit set", fields);
      const where = scope.kind === "release" ? `release ${scope.name}` : (milestone?.name ?? "");
      showFactoryDone(limit === null ? "Limit cleared" : "Limit saved", where);
      onSaved();
      onClose();
    } catch (e) {
      // PRL-FR-ASPK: a refused write keeps the dialog open and shows the error in it.
      logWarn(["frontend"], "factory limit refused", { ...fields, code: factoryErrorCode(e) });
      setError(factoryErrorMessage(e));
      setBusy(false);
    }
  };

  const save = () => {
    const limit = { money: fieldValue(money), tokens: fieldValue(tokens) };
    // The core refuses a value that is not positive (SPL-FR-OPOU); the dialog refuses text that is no number.
    if ((limit.money !== null && !Number.isFinite(limit.money)) || (limit.tokens !== null && !Number.isFinite(limit.tokens))) {
      setError("Enter a number, or leave the field empty.");
      return;
    }
    void write(limit);
  };

  const empty = money.trim() === "" && tokens.trim() === "";
  // The fields wait for the stored limit, so the read never overwrites what the author typed.
  const settled = stored !== null || readError !== null;
  return (
    <Modal label="Spend and limit" onClose={onClose} returnFocus={returnFocus} closeOnScrim={false}>
      <div data-testid="factory-limit-dialog">
        <div className="modal__head">
          <h2 className="modal__title">Spend and limit</h2>
        </div>
        <div className="modal__body fac-limit__body">
          <dl className="dash-spend" data-testid="factory-spend">
            {milestone && (
              <>
                <dt>{choice === "release" && milestone.release !== null ? `Release ${milestone.release}` : milestone.name}</dt>
                <dd>{spendWords(spent)}</dd>
              </>
            )}
            <dt>Project</dt>
            <dd>{spendWords(project)}</dd>
          </dl>
          {!milestone ? (
            <p className="fac-limit__note" data-testid="factory-limit-project">
              The project has no limit of its own. A limit is set for a milestone or a release, and
              the plan has none that is current.
            </p>
          ) : (
            <>
              <fieldset className="fac-limit__scope">
                <legend className="picker-field__label">Scope</legend>
                <label className="fac-limit__choice">
                  <input
                    type="radio"
                    name="factory-limit-scope"
                    checked={choice === "milestone"}
                    onChange={() => setChoice("milestone")}
                  />
                  <span>Milestone {milestone.name}</span>
                </label>
                <label className="fac-limit__choice">
                  <input
                    type="radio"
                    name="factory-limit-scope"
                    checked={choice === "release"}
                    disabled={milestone.release === null}
                    onChange={() => setChoice("release")}
                  />
                  <span>{milestone.release !== null ? `Release ${milestone.release}` : "Release (the milestone has none)"}</span>
                </label>
              </fieldset>
              <p className="fac-limit__note" data-testid="factory-limit-stored" role="status">
                {readError ?? (stored ? limitWords(stored.limit) : "Reading the stored limit…")}
              </p>
              <div className="fac-limit__fields">
                <div className="picker-field">
                  <label className="picker-field__label" htmlFor="factory-limit-money">
                    Money (USD)
                  </label>
                  <input
                    id="factory-limit-money"
                    className="input input--mono"
                    inputMode="decimal"
                    autoComplete="off"
                    placeholder="No limit"
                    disabled={!settled}
                    value={money}
                    onChange={(e) => setMoney(e.target.value)}
                  />
                </div>
                <div className="picker-field">
                  <label className="picker-field__label" htmlFor="factory-limit-tokens">
                    Tokens
                  </label>
                  <input
                    id="factory-limit-tokens"
                    className="input input--mono"
                    inputMode="numeric"
                    autoComplete="off"
                    placeholder="No limit"
                    disabled={!settled}
                    value={tokens}
                    onChange={(e) => setTokens(e.target.value)}
                  />
                </div>
              </div>
              <p className="fac-limit__note">An empty field sets no limit in that unit. At the limit, new runs pause. A limit changes no approval.</p>
            </>
          )}
          {error && (
            <p className="fac-limit__error" role="alert" data-testid="factory-limit-error">
              {error}
            </p>
          )}
        </div>
        <div className="modal__actions">
          <button type="button" className="btn btn--ghost" onClick={onClose}>
            {milestone ? "Cancel" : "Close"}
          </button>
          {milestone && (
            <>
              <button type="button" className="btn btn--default" disabled={busy} onClick={() => void write(null)}>
                Clear limit
              </button>
              <button type="button" className="btn btn--primary" disabled={busy || empty || !settled} onClick={save}>
                Save
              </button>
            </>
          )}
        </div>
      </div>
    </Modal>
  );
}
