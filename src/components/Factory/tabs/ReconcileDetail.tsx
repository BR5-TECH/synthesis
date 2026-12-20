/**
 * The detail of the selected Reconcile finding (`RCT-reconcile-tab.md`
 * RCT-FR-HZEN through RCT-FR-IMHM): the HLD hunk with its evidence and the
 * effect of an accept, an off-HLD item, the stale plan items, or an in sync
 * feature. Agent text and HLD text render as escaped text.
 */
import type { FactoryItem, ReconcileFinding } from "../../../types";
import { routeFactoryFromTab } from "../../../state/factoryTabs";
import type { HldHunk } from "./useHldHunk";
import { BADGES, effectLine, findingRef, hunkLines, inSyncLine } from "./rctModel";

export interface ReconcileDetailProps {
  finding: ReconcileFinding;
  hunk: HldHunk;
  items: readonly FactoryItem[];
  label: (id: string) => string;
  /** The capability of the feature in the HLD index, where known. */
  capability: string | null;
  busy: boolean;
  /** RCT-FR-RWLK: a request of Add to HLD… is being posted. */
  posting: boolean;
  onDiscuss: () => void;
  onAddToHld: () => void;
  onDismiss: () => void;
}

function Evidence({ finding, label }: { finding: ReconcileFinding; label: (id: string) => string }) {
  const { commits, runId, proofPath, answers } = finding.evidence;
  const itemId = finding.itemIds[0] ?? null;
  return (
    <div className="fac-rct__evidence" data-testid="rct-evidence">
      <span className="t-eyebrow">Evidence</span>
      {commits.map((c) => (
        <span key={c} className="fac-rct__commit" title={c}>
          {c.slice(0, 7)}
        </span>
      ))}
      {proofPath && itemId && (
        <button type="button" className="btn btn--ghost btn--sm" onClick={() => routeFactoryFromTab({ kind: "merge", itemId, runId })}>
          Proof of delivery
        </button>
      )}
      {runId && (
        <button type="button" className="btn btn--ghost btn--sm" onClick={() => routeFactoryFromTab({ kind: "run", runId, view: "run" })}>
          Run {itemId ? label(itemId) : ""}
        </button>
      )}
      {answers.map((a) => (
        <p key={`${a.pass}:${a.question}`} className="fac-rct__answer">
          Pass {a.pass}: {a.question} — {a.answer}
        </p>
      ))}
    </div>
  );
}

export function ReconcileDetail(props: ReconcileDetailProps) {
  const { finding, hunk, items, label, busy } = props;
  const badge = BADGES[finding.kind];
  const runItem = finding.itemIds[0] ? label(finding.itemIds[0]) : null;

  if (finding.kind === "hld_hunk") {
    const h = hunk.hunks?.hunks[hunk.current] ?? null;
    const placement = hunk.hunks?.resolutions[hunk.current];
    const start = placement?.kind === "resolved" ? placement.start : null;
    const lines = h ? hunkLines(h, hunk.file, start) : [];
    return (
      <section className="fac-rct__detail" aria-label="Finding" data-testid="rct-detail">
        <h2 className="fac-rct__title">
          HLD change {finding.featureId ? `for ${finding.featureId}` : ""}
          <span className="fac-rct__meta">
            {[finding.featureId, runItem ? `from run ${runItem}` : null].filter(Boolean).join(" · ")}
          </span>
        </h2>
        {hunk.proposal && <p className="fac-rct__why">{hunk.proposal.rationale}</p>}
        {hunk.error && (
          <p className="fac-rct__note" role="alert">
            {hunk.error}
          </p>
        )}
        <div className="diff fac-rct__hunk" data-testid="rct-hunk">
          <p className="fac-rct__where">
            {[finding.proposalRef?.path, props.capability, finding.featureId].filter(Boolean).join(" › ")}
          </p>
          {lines.map((line, i) => (
            <div key={i} className="diff-line fac-rct__line" data-sign={line.sign}>
              <span className="fac-rct__n">{line.n}</span>
              <span className="fac-rct__sign">{line.sign === "-" ? "−" : "+"}</span>
              <span className="fac-rct__text">{line.text}</span>
            </div>
          ))}
          {!h && !hunk.error && <p className="fac-rct__note">Reading the hunk…</p>}
        </div>
        {hunk.owed ? (
          <div className="fac-rct__actions">
            <p className="fac-rct__note">The hunk is accepted. The conversation is not told yet.</p>
            <button type="button" className="btn btn--sm" disabled={busy} onClick={() => void hunk.retryOwed()}>
              Retry
            </button>
          </div>
        ) : (
          <div className="fac-rct__actions">
            <button type="button" className="btn btn--primary btn--sm" disabled={busy || !h || !hunk.undecided} onClick={() => void hunk.accept()}>
              Accept hunk
            </button>
            <button type="button" className="btn btn--ghost btn--sm" disabled={busy || !h || !hunk.undecided} onClick={() => void hunk.reject()}>
              Reject
            </button>
            <button type="button" className="btn btn--ghost btn--sm" disabled={!h} onClick={props.onDiscuss}>
              Discuss
            </button>
            <span className="fac-rct__keys" aria-hidden="true">
              A R D
            </span>
          </div>
        )}
        <Evidence finding={finding} label={label} />
        <p className="fac-rct__effect" data-testid="rct-effect">
          <span className="t-eyebrow">Effect of accept</span> {effectLine(finding.featureId, items, label)}
        </p>
      </section>
    );
  }

  return (
    <section className="fac-rct__detail" aria-label="Finding" data-testid="rct-detail">
      <h2 className="fac-rct__title">
        <span className={`badge badge--${badge.tone}`}>{badge.words}</span> {findingRef(finding)}
      </h2>
      {finding.kind === "off_hld" && (
        <>
          <p className="fac-rct__why">{finding.itemIds.map(label).join(", ")} was built with no HLD feature.</p>
          <div className="fac-rct__actions">
            <button type="button" className="btn btn--sm" disabled={busy || props.posting} onClick={props.onAddToHld}>
              Add to HLD…
            </button>
            <button type="button" className="btn btn--ghost btn--sm" disabled={busy} onClick={props.onDismiss}>
              Keep off-HLD
            </button>
          </div>
          <Evidence finding={finding} label={label} />
        </>
      )}
      {finding.kind === "changed_since_planned" && (
        <>
          <p className="fac-rct__why">
            The HLD text of {finding.featureId ?? "the feature"} changed after these items were planned.
          </p>
          <ul className="fac-rct__items">
            {finding.itemIds.map((id) => (
              <li key={id} className="fac-rct__item">
                <span>{label(id)}</span>
                <button type="button" className="btn btn--ghost btn--sm" onClick={() => routeFactoryFromTab({ kind: "change_request", itemId: id })}>
                  Open
                </button>
              </li>
            ))}
          </ul>
          <div className="fac-rct__actions">
            <button type="button" className="btn btn--ghost btn--sm" disabled={busy} onClick={props.onDismiss}>
              Dismiss
            </button>
          </div>
        </>
      )}
      {finding.kind === "in_sync" && (
        <>
          <p className="fac-rct__why">{inSyncLine(finding)}</p>
          <div className="fac-rct__actions">
            <button type="button" className="btn btn--ghost btn--sm" disabled={busy} onClick={props.onDismiss}>
              Dismiss
            </button>
          </div>
        </>
      )}
    </section>
  );
}
