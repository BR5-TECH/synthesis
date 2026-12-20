/**
 * The header of the Factory region (`FRG-factory-region.md` FRG-FR-POKI): the
 * eyebrow, the source line, the component filter (FRG-FR-TVLZ), the autonomy
 * control (FRG-FR-UJCR, FRG-FR-QOFK), the spend line (FRG-FR-DZQO through
 * FRG-FR-WTPW) with its limit dialog (FRG-FR-OIFA), and the pause control
 * (FRG-FR-SYJN).
 */
import { useRef, useState, type ReactNode } from "react";

import * as api from "../../api";
import { logInfo, logWarn } from "../../logging";
import { factoryErrorCode } from "../../state/factoryErrors";
import { showFactoryRefusal } from "../../state/factoryToasts";
import type { FactoryComponent, FactoryLevel, FactoryState, Spend } from "../../types";
import type { WidgetState } from "../dashboardWidget";
import { LEVELS, pausedBy, spendAmount, spendTooltip } from "./factoryModel";
import { SetLimitDialog, type LimitMilestone } from "./SetLimitDialog";

interface Props {
  state: WidgetState<FactoryState>;
  /** FRG-FR-QOFK: the region shows the state that the core returns. */
  onState: (state: FactoryState) => void;
  source: string | null;
  components: FactoryComponent[];
  component: string | null;
  onComponent: (name: string | null) => void;
  spend: WidgetState<Spend>;
  /** The name of the scope of the spend line: a milestone name or `project`. */
  scopeName: string;
  /** FRG-FR-OIFA: the selected milestone with its release, or null for the project. */
  milestone: LimitMilestone | null;
  /** FRG-FR-ASPK: read the spend line again. */
  onSpendReload: () => void;
  /** FRG-FR-ICHO: the trailing end of the header, where the Floor toggle stands. */
  trailing?: ReactNode;
}

/** One segmented control of the design system (the `dm-seg` control). */
export function Segmented<T extends string>({
  label,
  options,
  value,
  onSelect,
  disabled,
  testId,
}: {
  label: string;
  options: readonly { value: T; label: string }[];
  value: T | null;
  onSelect: (value: T) => void;
  disabled?: boolean;
  testId?: string;
}) {
  return (
    <div className="dm-seg" role="radiogroup" aria-label={label} data-testid={testId}>
      {options.map((o) => (
        <button
          key={o.value}
          type="button"
          role="radio"
          className="dm-seg__btn"
          aria-checked={value === o.value}
          disabled={disabled}
          onClick={() => onSelect(o.value)}
        >
          {o.label}
        </button>
      ))}
    </div>
  );
}

const PROGRAM = "\u0000program";

export function FactoryHeader({
  state,
  onState,
  source,
  components,
  component,
  onComponent,
  spend,
  scopeName,
  milestone,
  onSpendReload,
  trailing,
}: Props) {
  const [busy, setBusy] = useState(false);
  const [limitOpen, setLimitOpen] = useState(false);
  const limitButton = useRef<HTMLButtonElement>(null);
  const data = state.data;

  // FRG-FR-UJCR / FRG-FR-QOFK: no confirmation, and no optimistic change: the
  // control shows the level that the core returns.
  const setLevel = async (level: FactoryLevel) => {
    if (!data || level === data.autonomy.project || busy) return;
    setBusy(true);
    try {
      const next = await api.setFactoryAutonomy({ kind: "project" }, level);
      logInfo(["frontend"], "factory autonomy set", { scope: "project", level: next.autonomy.project });
      onState(next);
    } catch (e) {
      logWarn(["frontend"], "factory autonomy refused", { scope: "project", code: factoryErrorCode(e) });
      showFactoryRefusal("Autonomy not changed", e);
    } finally {
      setBusy(false);
    }
  };

  // FRG-FR-SYJN.
  const togglePause = async () => {
    if (!data || busy) return;
    setBusy(true);
    const resume = data.paused !== null;
    try {
      const next = resume ? await api.resumeFactory() : await api.pauseFactory("author");
      logInfo(["frontend"], resume ? "factory resumed" : "factory paused", { reason: "author" });
      onState(next);
    } catch (e) {
      logWarn(["frontend"], resume ? "factory resume refused" : "factory pause refused", {
        code: factoryErrorCode(e),
      });
      showFactoryRefusal(resume ? "New runs not resumed" : "New runs not paused", e);
    } finally {
      setBusy(false);
    }
  };

  const spendData = spend.data;
  return (
    <div className="fac-head" data-testid="factory-header">
      <span className="fac-head__eyebrow">Factory</span>
      {source && (
        <span className="fac-head__source" data-testid="factory-source">
          {source}
        </span>
      )}
      <span className="fac-head__spacer" />
      {components.length > 0 && (
        <Segmented
          label="Component"
          testId="factory-components"
          options={[
            { value: PROGRAM, label: "Program" },
            ...components.map((c) => ({ value: c.name, label: c.name })),
          ]}
          value={component ?? PROGRAM}
          onSelect={(v) => onComponent(v === PROGRAM ? null : v)}
        />
      )}
      {data ? (
        <Segmented
          label="Autonomy"
          testId="factory-autonomy"
          options={LEVELS.map((l) => ({ value: l.level, label: l.label }))}
          value={data.autonomy.project}
          onSelect={(level) => void setLevel(level)}
          disabled={busy}
        />
      ) : state.error !== null ? (
        <span className="fac-head__error" role="alert">
          The Factory state could not be read. {state.error}
        </span>
      ) : (
        <span className="fac-head__muted">Loading…</span>
      )}
      {spendData && (
        <span
          className="fac-head__spend"
          data-testid="factory-spend"
          data-reached={spendData.reached ? "true" : undefined}
          title={spendTooltip(spendData)}
        >
          {spendAmount(spendData)} · {scopeName}
          {spendData.reached && <span className="fac-head__reached"> · limit reached</span>}
        </span>
      )}
      {spendData && (
        <button
          ref={limitButton}
          type="button"
          className="btn btn--ghost btn--sm"
          data-testid="factory-set-limit"
          onClick={() => setLimitOpen(true)}
        >
          Set limit…
        </button>
      )}
      {limitOpen && (
        <SetLimitDialog
          milestone={milestone}
          onClose={() => setLimitOpen(false)}
          onSaved={onSpendReload}
          returnFocus={limitButton.current}
        />
      )}
      {data && data.paused !== null && (
        <span className="fac-head__paused" data-testid="factory-paused">
          New runs paused by {pausedBy(data.paused.reason)}
        </span>
      )}
      {data && (
        <button
          type="button"
          className="btn btn--default btn--sm"
          onClick={() => void togglePause()}
          disabled={busy}
        >
          {data.paused !== null ? "Resume" : "Pause new runs"}
        </button>
      )}
      {trailing}
    </div>
  );
}
