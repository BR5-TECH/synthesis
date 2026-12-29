/**
 * The card of a drift check (`DCC-decision-cards.md` DCC-FR-LSPZ to
 * DCC-FR-MGIY): what the check does now, what it found by what it needs from the
 * author, and what became of it. The decisions are on the page of the check.
 */
import { useRef } from "react";

import * as api from "../../../api";
import { cliVendorName } from "../../../cliVendors";
import { askDriftFocus, checkNextPart, stopDrift, undoDifferences, useDrift, useNextCheck } from "../../../state/driftChecks";
import { editsOf, openTotal, undoable } from "../../../state/driftRules";
import { runsRemovedByDiscard } from "../../../state/graduation";
import type { DriftCheck, GraduationQueue } from "../../../types";
import { useFactoryLoad } from "../../Factory/useFactoryLoad";
import { count, partsWords, runningWords } from "../../Drift/words";
import { Name, OpenCard, QuietLine } from "./CardParts";
import type { CardHost } from "./DecisionCard";

/** DCC-FR-LSPZ: one row for each kind, with what the author does. */
const ROWS = [
  { key: "oldText", name: "The HLD is behind", does: "You decided something newer. Confirm it, and the text follows." },
  { key: "missingWork", name: "Work is missing", does: "The HLD promises it, and the code does not do it. Build it, or drop it." },
  { key: "yourCall", name: "Only you can say", does: "No decision explains the difference. Say which side is right." },
] as const;

function RunningCard({ check, request, onClose }: { check: DriftCheck; request: string; onClose?: () => void }) {
  const { id, runId } = check.summary;
  const { isBusy, failed } = useDrift(id);
  const queue = useFactoryLoad<GraduationQueue>("drift_run", api.listGraduationQueue, { enabled: true, key: runId, events: ["run"] }).data;
  const run = queue?.runs.find((r) => r.id === runId);
  const backend = run?.liveTurn?.backend;
  // Between two turns no agent works, and the name stays.
  const agent = useRef<string | null>(null);
  if (backend) agent.current = backend.kind === "cli" ? cliVendorName(backend.vendor) : backend.name;
  const behind = run ? runsRemovedByDiscard(queue, run).length : 0;
  return (
    <OpenCard
      title={request}
      testId="card-drift"
      onClose={onClose}
      error={failed}
      facts={[
        ["Now", runningWords(check)],
        ["Agent", agent.current],
      ]}
      actions={
        <button type="button" className="btn btn--default btn--sm" disabled={isBusy} onClick={() => void stopDrift(id, runId)}>
          Stop
        </button>
      }
      note={behind > 0 ? `This also stops ${count(behind, "check")} that ${behind === 1 ? "waits" : "wait"} behind it.` : undefined}
    />
  );
}

/** DCC-FR-VZRU: the line of a decided check. */
function DecidedLine({ check, host }: { check: DriftCheck; host: CardHost }) {
  const { id, parts } = check.summary;
  const view = useDrift(id);
  const { differences } = check;
  const places = differences.filter((d) => d.state !== "kept").reduce((n, d) => n + editsOf(d, d.answer).length, 0);
  const ids = undoable(check);
  const at = differences.flatMap((d) => d.decidedAt ?? []).sort().pop();
  const show = (checkId: string) => {
    askDriftFocus(checkId);
    host.onShow({ kind: "drift", checkId });
  };
  useNextCheck(id, parts.left > 0);
  return (
    <>
      <QuietLine
        at={at}
        testId="drift-decided"
        action={
          ids.length > 0 && (
            <button type="button" className="dash-link" disabled={view.isBusy} onClick={() => void undoDifferences(id, { ids, later: [] }).then(host.onChanged)}>
              Undo
            </button>
          )
        }
      >
        <Name onOpen={() => show(id)}>{count(differences.length, "difference")}</Name> decided
        {places > 0 && `, the HLD is updated in ${count(places, "place")}`}
      </QuietLine>
      {view.failed && (
        <p className="dash-card__error" role="alert">
          {view.failed}
        </p>
      )}
      {parts.left > 0 && (
        <div className="drift-next">
          <button type="button" className="btn btn--default btn--sm" disabled={view.isBusy} onClick={() => void checkNextPart(id).then((next) => next && show(next))}>
            Check the next part
          </button>
          <span>{partsWords(check.summary)}</span>
        </div>
      )}
    </>
  );
}

export function DriftCard({ checkId, request, host, onClose }: {
  checkId: string;
  /** The request, for a check that is not read yet. */
  request: string;
  host: CardHost;
  onClose?: () => void;
}) {
  const { check, error, isGone } = useDrift(checkId);
  if (!check) {
    if (isGone) return <QuietLine testId="card-closed">Closed {request}. The project keeps this check no more.</QuietLine>;
    return <QuietLine>{error ? `The check could not be read. ${error}` : `Reading ${request}…`}</QuietLine>;
  }
  const { state, open } = check.summary;
  if (state === "waiting" || state === "running") {
    return host.shownDrift === checkId ? (
      <QuietLine>{runningWords(check)}</QuietLine>
    ) : (
      <RunningCard check={check} request={check.summary.request} onClose={onClose} />
    );
  }
  // DCC-FR-MGIY.
  if (check.differences.length === 0) return null;
  const left = openTotal(check);
  if (left === 0) return <DecidedLine check={check} host={host} />;
  if (host.shownDrift === checkId) return <QuietLine testId="drift-shown">{count(left, "difference")} open at the right</QuietLine>;
  return (
    <section className="dash-card drift-card" aria-label={count(left, "difference")} data-testid="card-drift">
      <dl className="drift-card__rows">
        {ROWS.filter(({ key }) => open[key] > 0).map(({ key, name, does }) => (
          <div key={key}>
            <dt>
              <strong>{open[key]}</strong> {name}
            </dt>
            <dd>{does}</dd>
          </div>
        ))}
      </dl>
      <div className="dash-card__acts">
        <button
          type="button"
          className="btn btn--primary btn--sm"
          onClick={() => {
            askDriftFocus(checkId);
            host.onShow({ kind: "drift", checkId });
          }}
        >
          Start
        </button>
        <span>You can stop after each step.</span>
      </div>
    </section>
  );
}
