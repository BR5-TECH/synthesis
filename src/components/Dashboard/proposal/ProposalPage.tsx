/**
 * The page of a plan proposal in the side of the Dashboard
 * (`DPR-dashboard-proposal-review.md` DPR-FR-VDGK to DPR-FR-LWFN): each part in
 * full, in the order of the work, in one scroll, with one decision at the foot.
 */
import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import { rowTitle } from "../../../state/mapPlan/derive";
import { changedRows, noteRead, useReadTexts, type PartChange } from "../../../state/mapPlan/readTexts";
import type { FactoryPlan } from "../../../state/factoryPlan";
import type { FactoryItem, FactoryState } from "../../../types";
import { ActButtons, ActSentence, DiscussForm, RejectForm } from "./Foot";
import { canLeaveOut, count, kindWord, partsOf, textOf, whatOf, whenOf, type Part } from "./proposalModel";
import { ProposalPart } from "./ProposalPart";
import { useProposalReview } from "./useProposalReview";

export function ProposalPage({
  discussionId,
  proposalId,
  at,
  factory,
  plan,
  agent,
  onDecided,
  onSay,
  onDiscuss,
  onOpen,
}: {
  discussionId: string;
  proposalId: string;
  /** DPR-FR-JXFI: the part to show first, with a new object for each request. */
  at: { rowKey?: string };
  factory: FactoryState | null;
  plan: FactoryPlan | null;
  agent: string;
  onDecided: () => void;
  /** Post a message of the author where the agent proposed this. It answers whether the message went. */
  onSay: (text: string) => Promise<boolean>;
  /** DPR-FR-KDNW: a part is the subject of the next message. Null for a proposal of another discussion (DPR-FR-WVMJ). */
  onDiscuss: ((name: string) => void) | null;
  onOpen: (item: FactoryItem) => void;
}) {
  const [rejecting, setRejecting] = useState(false);
  const [about, setAbout] = useState<string | null>(null);
  const [sending, setSending] = useState(false);
  const review = useProposalReview({ discussionId, proposalId, factory, plan, onDecided, onSay: (text) => void onSay(text) });
  const { proposal, held } = review;
  const body = useRef<HTMLDivElement>(null);
  const [current, setCurrent] = useState<string | null>(null);
  const parts = useMemo(() => (proposal ? partsOf(proposal) : []), [proposal]);

  const goTo = useCallback((key: string, focus: boolean) => {
    const part = body.current?.querySelector<HTMLElement>(`[data-part="${CSS.escape(key)}"]`);
    if (!part) return;
    part.scrollIntoView?.({ block: "start" });
    if (focus) part.focus({ preventScroll: true });
    setCurrent(key);
  }, []);
  const known = parts.length > 0;
  useEffect(() => {
    if (known && at.rowKey) goTo(at.rowKey, true);
  }, [known, at, goTo]);

  // DPR-FR-CMZE: the first text that shows is the one that a later change is compared with.
  const read = useReadTexts(proposalId);
  useEffect(() => {
    if (held && read === null) noteRead(held, textOf);
  }, [held, read]);
  const changedBefore = held ? changedRows(held, read, textOf) : new Map<string, PartChange>();
  const changed = parts.filter((p) => changedBefore.has(p.key));

  if (!proposal || !held) {
    return (
      <p className="dash-side__note" role="status">
        {review.unavailable ? "The proposal could not be read." : proposal === undefined ? "Reading the proposal…" : "The agent took this proposal back."}
      </p>
    );
  }

  const busy = review.state.busy !== null;
  const firstKey = parts[0]?.key ?? null;
  const onScroll = () => {
    const box = body.current?.getBoundingClientRect();
    if (!box) return;
    let at: string | null = null;
    for (const el of body.current!.querySelectorAll<HTMLElement>("[data-part]")) {
      if (el.getBoundingClientRect().top - box.top <= 48) at = el.dataset.part ?? at;
      else break;
    }
    if (at !== null && at !== current) setCurrent(at);
  };
  /** The button of a part: its number, and its name. */
  const jumps = parts.filter((p) => parts.length <= 6 || p.level !== "task");
  const lists = (part: Part) => part.level === "milestone" && parts.some((p) => p.level === "item");
  return (
    <div className="dash-proposal" data-takes-focus data-testid="proposal-page">
      {review.state.error && (
        <p className="dash-proposal__line" data-tone="bad" role="alert">
          {review.state.error}
        </p>
      )}
      {onDiscuss === null && (
        <p className="dash-proposal__line" role="note">
          {agent} proposed this in another discussion. Your messages here go to that discussion.
        </p>
      )}
      {changed.length > 0 && (
        <p className="dash-proposal__line" role="status">
          <span>
            {agent} changed {changed.length === 1 ? `1 part: ${rowTitle(changed[0].row)}` : `${changed.length} parts`}.
          </span>
          <button
            type="button"
            className="dash-link"
            onClick={() => noteRead(held, textOf)}
          >
            Show the text without marks
          </button>
        </p>
      )}
      {parts.length > 1 && (
        <nav className="dash-proposal__jump" aria-label="Parts of the proposal">
          {jumps.map((p) => (
            <button
              key={p.key}
              type="button"
              className="btn btn--ghost btn--sm"
              aria-current={(current ?? firstKey) === p.key || undefined}
              onClick={() => goTo(p.key, false)}
              title={rowTitle(p.row)}
            >
              {p.number !== null && <b>{p.number}</b>}
              <span>{p.number === null && p.level !== "other" ? kindWord(whatOf(p.row, proposal, review.kindOf)) : rowTitle(p.row)}</span>
            </button>
          ))}
        </nav>
      )}
      <div className="dash-proposal__body" ref={body} onScroll={onScroll}>
        {parts.map((part) => (
          <ProposalPart
            key={part.key}
            part={part}
            parts={parts}
            proposal={proposal}
            agentRow={held.rows.find((r) => r.key === part.key) ?? part.row}
            before={changedBefore.get(part.key) ?? null}
            factory={factory}
            kindOf={review.kindOf}
            busy={busy}
            canLeaveOut={canLeaveOut(proposal, part)}
            onLeaveOut={() => review.leaveOut(part.key)}
            onTakeBack={() => review.takeBack(part.key)}
            onDiscuss={() => (onDiscuss ?? setAbout)(rowTitle(part.row))}
            onOpen={onOpen}
          >
            {lists(part) && (
              <ol className="dash-part__list">
                {parts
                  .filter((p) => p.level === "item")
                  .map((p) => (
                    <li key={p.key}>
                      <button type="button" className="dash-link" onClick={() => goTo(p.key, false)}>
                        {rowTitle(p.row)}
                      </button>
                      <small>{whenOf(p, parts) || count(parts.filter((t) => t.head === p.key).length, "task")}</small>
                    </li>
                  ))}
              </ol>
            )}
          </ProposalPart>
        ))}
      </div>
      {(review.act !== "none" || review.state.stopped) && (
        <footer className="dash-proposal__foot">
          {about !== null ? (
            <DiscussForm
              key={about}
              name={about}
              busy={sending}
              onCancel={() => setAbout(null)}
              onSend={(text) => {
                setSending(true);
                void onSay(`About "${about}": ${text.trim()}`).then((ok) => {
                  setSending(false);
                  if (ok) setAbout(null);
                });
              }}
            />
          ) : rejecting ? (
            <RejectForm
              busy={busy}
              onCancel={() => setRejecting(false)}
              onReject={(reason) => {
                void review.reject(reason).then((ok) => ok && setRejecting(false));
              }}
            />
          ) : (
            <>
              <ActSentence review={review} factory={factory} />
              <div className="dash-proposal__acts">
                <ActButtons review={review} onReject={() => setRejecting(true)} />
              </div>
            </>
          )}
        </footer>
      )}
    </div>
  );
}
