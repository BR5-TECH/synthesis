/**
 * The findings ledger: every finding of a run and where it stands
 * (`../../../specifications/ui/RTL-run-timeline.md` RTL-FR-KNAT through
 * RTL-FR-GHQZ).
 */

import { useId } from "react";

import {
  countFindingStates,
  findingState,
  findingStateLabel,
  findingsWord,
  type FindingState,
  type RunFinding,
  type SpeakingSteps,
} from "../../state/graduation";

export interface FindingsLedgerProps {
  findings: readonly RunFinding[];
  speaking: SpeakingSteps;
  /** RTL-FR-LILR: brings into view what settles the finding, or who raised it. */
  onReveal: (finding: RunFinding) => void;
}

/** RTL-FR-PVJR: "still open after 2 reviews". */
function persistence(finding: RunFinding): string | null {
  if (finding.status !== "open" || finding.unresolvedCount === 0) return null;
  const reviews = finding.unresolvedCount === 1 ? "1 review" : `${finding.unresolvedCount} reviews`;
  return `still open after ${reviews}`;
}

export function FindingsLedger({ findings, speaking, onReveal }: FindingsLedgerProps) {
  const id = useId();
  if (findings.length === 0) return null;
  const states = new Map(findings.map((held) => [held, findingState(held, speaking)]));
  const counts = countFindingStates([...states.values()]);
  // RTL-FR-KNAT: the newest review first.
  const passes = [...new Set(findings.map((held) => held.pass))].sort((a, b) => b - a);
  return (
    <section className="run-ledger" aria-label="Findings" data-testid="run-findings-ledger">
      <div className="run-ledger__head">
        <h4 className="t-eyebrow">Findings</h4>
        <span className="run-ledger__meta">
          {findingsWord(findings.length)} from{" "}
          {passes.length === 1 ? "1 review" : `${passes.length} reviews`}
        </span>
      </div>
      {counts.length > 0 && (
        <>
          <span className="run-ledger__bar" aria-hidden="true">
            {counts.map(({ state, count }) => (
              <span key={state} data-state={state} style={{ flexGrow: count }} />
            ))}
          </span>
          <p className="run-ledger__counts" data-testid="run-findings-counts">
            {counts.map(({ state, count }) => `${count} ${findingStateLabel(state)}`).join(" · ")}
          </p>
        </>
      )}
      {passes.map((pass) => (
        <div key={pass} className="run-ledger__group">
          <p className="t-eyebrow" id={`${id}-pass-${pass}`}>
            Pass {pass} review
          </p>
          <ul aria-labelledby={`${id}-pass-${pass}`}>
            {findings
              .filter((held) => held.pass === pass)
              .map((held) => (
                <LedgerRow
                  key={held.id}
                  held={held}
                  state={states.get(held) ?? null}
                  onReveal={() => onReveal(held)}
                />
              ))}
          </ul>
        </div>
      ))}
      {counts.length > 0 && (
        <p className="run-ledger__foot">
          A finding is verified only when a later review finds it resolved.
        </p>
      )}
    </section>
  );
}

function LedgerRow({
  held,
  state,
  onReveal,
}: {
  held: RunFinding;
  state: FindingState | null;
  onReveal: () => void;
}) {
  const words = state ? findingStateLabel(state) : `raised in pass ${held.pass}`;
  const still = persistence(held);
  return (
    <li>
      <button
        type="button"
        className="run-ledger__row"
        aria-label={[`${held.id}. ${held.finding.description.trim().replace(/\.$/, "")}`, words, still]
          .filter(Boolean)
          .join(". ")}
        data-testid={`run-finding-${held.id}`}
        onClick={onReveal}
      >
        <span className="t-meta">{held.id}</span>
        <span className="run-ledger__text">{held.finding.description}</span>
        <span className="run-ledger__state">
          {state && <span className="run-ledger__dot" data-state={state} aria-hidden="true" />}
          {words}
        </span>
        {still && <span className="run-ledger__still">{still}</span>}
      </button>
    </li>
  );
}
