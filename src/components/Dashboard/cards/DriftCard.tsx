/**
 * The card of a drift check (`DCC-decision-cards.md` DCC-FR-LSPZ to
 * DCC-FR-MGIY): what the check does now, what it found by what it needs from the
 * author, and what became of it. The decisions are on the page of the check.
 */
import { useRef } from "react";

import * as api from "../../../api";
import { cliVendorName } from "../../../cliVendors";
import { askDriftFocus, checkNextPart, continueDrift, findKnownCheck, stopDrift, undoDifferences, useDrift } from "../../../state/driftChecks";
import { useDefaultAgentName } from "../../../state/defaultAgentName";
import { comparedNothing, openTotal, placesOf, undoable } from "../../../state/driftRules";
import type { DriftCheck, DriftCheckSummary, GraduationQueue } from "../../../types";
import { useFactoryLoad } from "../../Factory/useFactoryLoad";
import { AREA_NAMES, count, knownWords, partsWords, plannedWords, runningWords } from "../../Drift/words";
import { useDriftStop, type DriftStop } from "../../Drift/useDriftStop";
import { Name, OpenCard, QuietLine } from "./CardParts";
import type { CardHost } from "./DecisionCard";

/** DCC-FR-LSPZ: one row for each kind, with what the author does. */
const rowsOf = ({ oldText, missingWork, missingTest, yourCall, small }: DriftCheckSummary["open"]) =>
  [
    { n: oldText, name: "The HLD is behind", does: "You decided something newer. Confirm it, and the text follows." },
    { n: missingWork + missingTest, name: "Work is missing", does: missingWork > 0 ? "It is promised, and it is not built. Build it, or drop it." : "Some behaviors have no test. Say if they need one." },
    { n: yourCall, name: "Only you can say", does: "No decision explains the difference. Say which side is right." },
    { n: small, name: "Small corrections", does: "None of them changes the HLD. Look through them, and take them together." },
  ].filter(({ n }) => n > 0);

function RunningCard({ check, request, onClose }: { check: DriftCheck; request: string; onClose?: () => void }) {
  const { id, runId, area } = check.summary;
  const name = useDefaultAgentName();
  const { isBusy, failed } = useDrift(id);
  const queue = useFactoryLoad<GraduationQueue>("drift_run", api.listGraduationQueue, { enabled: runId !== null, key: runId ?? "", events: ["run"] }).data;
  const run = queue?.runs.find((r) => r.id === runId);
  const backend = run?.liveTurn?.backend;
  // Between two turns no agent works, and the name stays.
  const agent = useRef<string | null>(null);
  if (backend) agent.current = backend.kind === "cli" ? cliVendorName(backend.vendor) : backend.name;
  return (
    <OpenCard
      title={request}
      testId="card-drift"
      onClose={onClose}
      error={failed}
      facts={[
        ["Compares", AREA_NAMES[area]],
        ["Now", runningWords(check, name)],
        ["Agent", agent.current],
      ]}
      // DCC-FR-RKJG: a check of the default agent has no run. The author stops its turn.
      actions={runId !== null && (
        <button type="button" className="btn btn--default btn--sm" disabled={isBusy} onClick={() => void stopDrift(id, runId)}>
          Stop
        </button>
      )}
    />
  );
}

/** DCC-FR-VZRU, DCC-FR-NWSK: how a check goes on: in the same run, or with a new check of the parts that are left. */
function GoOn({ check, stop, onShow }: { check: DriftCheck; stop: DriftStop | null | undefined; onShow: (checkId: string) => void }) {
  const { id, parts } = check.summary;
  const { isBusy } = useDrift(id);
  const agent = useDefaultAgentName();
  if (stop === undefined || (parts.left === 0 && !stop)) return null;
  const act = stop?.runId
    ? { name: "Continue", run: () => void continueDrift(id, stop.runId!) }
    : parts.left > 0
      ? { name: "Check the next part", run: () => void checkNextPart(id).then((next) => next && onShow(next)) }
      : null;
  return (
    <div className="drift-next">
      {act && (
        <button type="button" className="btn btn--default btn--sm" disabled={isBusy} onClick={act.run}>
          {act.name}
        </button>
      )}
      <span>{[stop?.words, parts.total > 0 ? partsWords(check.summary, agent) : stop?.runId ? null : `Ask ${agent} to start it again.`].filter(Boolean).join(" ")}</span>
    </div>
  );
}

/** DCC-FR-MGIY: a check that found nothing new. It says so, and never goes away without a word. */
function NothingFound({ check, stop, host }: { check: DriftCheck; stop: DriftStop | null | undefined; host: CardHost }) {
  const { id, knownOpen, request } = check.summary;
  const { isBusy, failed } = useDrift(id);
  const known = knownWords(check.summary);
  const more = plannedWords(check.summary);
  const show = (checkId: string) => {
    askDriftFocus(checkId);
    host.onShow({ kind: "drift", checkId });
  };
  return (
    <>
      <QuietLine
        testId="drift-nothing"
        action={
          known !== "" && (
            <button type="button" className="dash-link" disabled={isBusy} onClick={() => void findKnownCheck(id).then((found) => found && show(found))}>
              Show {knownOpen === 1 ? "it" : "them"}
            </button>
          )
        }
      >
        {known !== "" ? `Nothing new. ${known}` : stop !== null ? <Name onOpen={() => show(id)}>{request}</Name> : comparedNothing(check) ? "The check compared nothing." : "The check found no difference."} {more}
      </QuietLine>
      {failed && (
        <p className="dash-card__error" role="alert">
          {failed}
        </p>
      )}
      <GoOn check={check} stop={stop} onShow={show} />
    </>
  );
}

/** DCC-FR-VZRU: the line of a decided check. */
function DecidedLine({ check, stop, host }: { check: DriftCheck; stop: DriftStop | null | undefined; host: CardHost }) {
  const { id } = check.summary;
  const view = useDrift(id);
  const more = plannedWords(check.summary);
  const { differences } = check;
  const places = placesOf(check);
  const ids = undoable(check);
  const at = differences.flatMap((d) => d.decidedAt ?? []).sort().pop();
  const show = (checkId: string) => {
    askDriftFocus(checkId);
    host.onShow({ kind: "drift", checkId });
  };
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
      {more && <p className="drift-more">{more}</p>}
      <GoOn check={check} stop={stop} onShow={show} />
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
  const agent = useDefaultAgentName();
  const stop = useDriftStop(check);
  if (!check) {
    if (isGone) return <QuietLine testId="card-closed">Closed {request}. The project keeps this check no more.</QuietLine>;
    return <QuietLine>{error ? `The check could not be read. ${error}` : `Reading ${request}…`}</QuietLine>;
  }
  const { state, open, area } = check.summary;
  if (state === "waiting" || state === "running") {
    return host.shownDrift === checkId ? (
      <QuietLine>{runningWords(check, agent)}</QuietLine>
    ) : (
      <RunningCard check={check} request={check.summary.request} onClose={onClose} />
    );
  }
  if (check.differences.length === 0) return <NothingFound check={check} stop={stop} host={host} />;
  const left = openTotal(check);
  if (left === 0) return <DecidedLine check={check} stop={stop} host={host} />;
  if (host.shownDrift === checkId) return <QuietLine testId="drift-shown">{count(left, "difference")} open at the right</QuietLine>;
  const more = plannedWords(check.summary);
  return (
    <section className="dash-card drift-card" aria-label={count(left, "difference")} data-testid="card-drift">
      <p className="drift-card__what">{AREA_NAMES[area]}</p>
      <dl className="drift-card__rows">
        {rowsOf(open).map(({ n, name, does }) => (
          <div key={name}>
            <dt>
              <strong>{n}</strong> {name}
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
        <span>You can stop after each step.{more && ` ${more}`}</span>
      </div>
      {/* DCC-FR-NWSK: what it found can be decided before it goes on. */}
      {stop && <GoOn check={check} stop={stop} onShow={(next) => host.onShow({ kind: "drift", checkId: next })} />}
    </section>
  );
}
