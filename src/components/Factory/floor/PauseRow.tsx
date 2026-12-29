/**
 * FFL-FR-OWSW: the state row below an agent comment that reports a pause of
 * new runs. A pause only lowers risk, so it is the one write that an agent
 * makes with no confirmation; **Resume new runs** is the author's.
 */
import { useState } from "react";

import * as api from "../../../api";
import { logInfo, logWarn } from "../../../logging";
import { factoryErrorCode } from "../../../state/factoryErrors";
import { showFactoryDone, showFactoryRefusal } from "../../../state/factoryToasts";
import type { FactoryPause } from "../../../types";
import type { DecisionContext } from "../../../types/conversation";

export function PauseRow({
  by,
  paused,
  decidedAt,
  onResumed,
}: {
  /** Who paused, in words. */
  by: string;
  /** The pause of the Factory state now. Null where new runs run again, and undefined until the state is read. */
  paused: FactoryPause | null | undefined;
  /** DCC-FR-JRZT: where the author decides. */
  decidedAt?: DecisionContext;
  onResumed: () => void;
}) {
  const [busy, setBusy] = useState(false);
  const resume = async () => {
    setBusy(true);
    try {
      await api.resumeFactory(decidedAt);
      logInfo(["frontend"], "factory resumed from the floor", { outcome: "resumed" });
      showFactoryDone("New runs resumed");
      onResumed();
    } catch (e) {
      logWarn(["frontend"], "factory resume refused", { outcome: factoryErrorCode(e) });
      showFactoryRefusal("New runs not resumed", e);
    } finally {
      setBusy(false);
    }
  };
  if (paused === null) {
    return (
      <p className="fac-floor__line" role="status" data-testid="floor-pause-row">
        New runs were paused by {by}. They run again.
      </p>
    );
  }
  return (
    <div className="fac-floor__pause" role="status" data-testid="floor-pause-row">
      <span className="fac-floor__pause-dot" aria-hidden="true" />
      <span className="fac-floor__pause-word">paused</span>
      <span className="fac-floor__pause-by">by {by}</span>
      {paused && (
        <button
          type="button"
          className="btn btn--sm"
          disabled={busy}
          onClick={() => void resume()}
        >
          Resume new runs
        </button>
      )}
    </div>
  );
}
