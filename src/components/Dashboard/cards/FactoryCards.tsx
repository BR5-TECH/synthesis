/**
 * The cards of the work (`DCC-decision-cards.md`): the question of a run
 * (DCC-FR-SJDB), a merge (DCC-FR-DRQG, DCC-FR-DNEH), a Go (DCC-FR-TEVZ,
 * DCC-FR-GZUK), a failed run (DCC-FR-QYYU), the limit (DCC-FR-LLJC), and a
 * follow-up of a run (DCC-FR-ZIOD). Each fact comes from a loader, and each act
 * is one operation of the core.
 */
import { useCallback, useMemo, useState, type ReactNode } from "react";

import * as api from "../../../api";
import type { SideThing } from "../../../state/dashboardView";
import { openGo } from "../../../state/batchDecision";
import { milestoneOf, type FactoryPlan } from "../../../state/factoryPlan";
import { openProposedGo } from "../../../state/mapPlan/packages";
import { requestTabView } from "../../../state/factoryTabRequests";
import { factoryTabId, runEntryRequestId } from "../../../state/factoryTabs";
import { followUpEntryId } from "../../../state/graduation/runEntries";
import type { FactoryState, GoPreview, GraduationRun, InboxItem, Spend, SpendScope } from "../../../types";
import { withReason, type DecisionContext } from "../../../types/conversation";
import { useCountdownClock } from "../../../hooks/useCountdownClock";
import { OverflowMenu } from "../../OverflowMenu";
import { RejectReason } from "../../RejectReason";
import { RunEscalationForm } from "../../GraduationRuns/escalation";
import { afterDiscard, failureHeadline, waitersOf } from "../../Factory/tabs/frtModel";
import { goFeatures, goRows, goStarts, seenOf, summaryLine } from "../../Factory/tabs/goModel";
import { freeSlots } from "../../Factory/tabs/btdModel";
import { mergeReasonWords, mergeRefusalWords } from "../../Factory/tabs/mgdModel";
import { SendBackForm } from "../../Factory/tabs/SendBackForm";
import { useFactoryLoad } from "../../Factory/useFactoryLoad";
import { spendAmount } from "../../Factory/factoryModel";
import { agentWaitsFact, newWorkWords, rejectWords } from "../side/waitsModel";
import { OpenCard, type Fact } from "./CardParts";
import { FollowUpActs, startWords } from "../proposal/FollowUpActs";
import { useFollowUp } from "../proposal/useFollowUp";
import { useDecision } from "./useDecision";

export interface WorkCardProps {
  item: InboxItem;
  /** DCC-FR-JRZT: where the author decides. */
  at: DecisionContext;
  state: FactoryState | null;
  plan: FactoryPlan | null;
  /** DCC-FR-UYDF: open a thing in the side. */
  onShow: (thing: SideThing) => void;
  /** The core took the decision. */
  onDecided: () => void;
  onClose?: () => void;
}

function Link({ onClick, children }: { onClick: () => void; children: ReactNode }) {
  return (
    <button type="button" className="dash-link" onClick={onClick}>
      {children}
    </button>
  );
}

const nameOf = (plan: FactoryPlan | null, state: FactoryState | null, id: string): string =>
  plan?.byId.get(id)?.name ?? state?.items.find((i) => i.itemId === id)?.name ?? id;

function useRun(runId: string | null) {
  const load = useCallback(() => (runId ? api.getGraduationRun(runId) : Promise.resolve(null)), [runId]);
  return useFactoryLoad<GraduationRun | null>("card_run", load, { enabled: runId !== null, key: runId ?? "", events: ["run", "factory"] });
}

/** What the card says while its facts are read, or cannot be read. */
function Reading({ title, error, onRetry, onClose }: { title: string; error: string | null; onRetry: () => void; onClose?: () => void }) {
  return (
    <OpenCard
      title={title}
      onClose={onClose}
      error={error}
      actions={
        error ? (
          <button type="button" className="btn btn--default btn--sm" onClick={onRetry}>
            Try again
          </button>
        ) : undefined
      }
    >
      {!error && <p className="dash-card__text">Reading the facts…</p>}
    </OpenCard>
  );
}

/** DCC-FR-SJDB. */
export function QuestionCard({ item, at, state, plan, onShow, onDecided, onClose }: WorkCardProps) {
  const run = useRun(item.runId);
  const clock = useCountdownClock([item.liveUntil]);
  const title = item.itemId ? nameOf(plan, state, item.itemId) : item.title;
  if (!run.data?.escalation) return <Reading title={item.title} error={run.error} onRetry={run.refresh} onClose={onClose} />;
  const pass = state?.items.find((i) => i.itemId === item.itemId)?.latestRun?.pass ?? null;
  // One question is the title of the card, so the block does not say it again.
  const { questions } = run.data.escalation;
  const only = questions.length === 1 ? questions[0] : null;
  return (
    <OpenCard
      title={only ? only.question : `${title} asks you`}
      aside={agentWaitsFact(item, clock)?.replace(/^agent waits · /, "")}
      onClose={onClose}
      testId="card-question"
    >
      <p className="dash-card__text">
        <Link onClick={() => item.runId && onShow({ kind: "run", runId: item.runId, view: "question" })}>{title}</Link> waits for
        this answer{pass !== null ? `, in pass ${pass}` : ""}.
      </p>
      <div className="dash-card__block" data-single={only ? "true" : undefined}>
        <RunEscalationForm run={run.data} busy={false} onAnswered={onDecided} decidedAt={at} />
      </div>
    </OpenCard>
  );
}

const CHECK_WORDS = { passed: "Passed", failed: "Failed", running: "They run now", unknown: "Not read" } as const;

/** DCC-FR-DRQG, DCC-FR-DNEH. */
export function MergeCard({ item, at, state, plan, onShow, onDecided, onClose }: WorkCardProps) {
  const [sendingBack, setSendingBack] = useState(false);
  const itemId = item.itemId ?? "";
  const factory = state?.items.find((i) => i.itemId === itemId) ?? null;
  const merge = factory?.merge ?? item.merge ?? null;
  const loadFacts = useCallback(() => api.getRunChangeFacts(item.runId ?? ""), [item.runId]);
  const facts = useFactoryLoad("card_change_facts", loadFacts, { enabled: item.runId !== null, key: item.runId ?? "", events: ["factory"] });
  const loadPull = useCallback(() => api.getRunPullRequest(item.runId ?? ""), [item.runId]);
  const pull = useFactoryLoad("card_pull_request", loadPull, { enabled: item.runId !== null, key: item.runId ?? "", events: ["factory"] });
  const { busy, error, decide } = useDecision(onDecided);
  const name = nameOf(plan, state, itemId);
  const base = pull.data?.pullRequest?.base ?? pull.data?.targetBranch ?? "the main branch";
  const change = facts.data;
  const green = merge?.state === "green" && merge.head !== null;
  const show = () => onShow({ kind: "merge", itemId });

  const rows: Fact[] = [
    [
      "Review",
      item.reviewVerdict
        ? `${item.reviewVerdict === "ready" ? "Ready" : "Needs changes"}${factory?.latestRun ? `, pass ${factory.latestRun.pass}` : ""}`
        : "No verdict",
    ],
    [
      "Checks",
      change ? `${CHECK_WORDS[change.checks.state]}${change.checks.failed.length > 0 ? `: ${change.checks.failed.join(", ")}` : ""}` : facts.error ? "Not read" : "Reading…",
    ],
    ["Proof", item.proofAttached ? <Link onClick={show}>Read the proof</Link> : "No proof"],
    [
      "Change",
      change ? (
        <Link onClick={show}>
          {change.files} {change.files === 1 ? "file" : "files"} <span className="dash-card__plus">+{change.added}</span>{" "}
          <span className="dash-card__minus">−{change.removed}</span>
        </Link>
      ) : facts.error ? (
        "Not read"
      ) : (
        "Reading…"
      ),
    ],
    ["Merge rule", merge?.rule === "when_green" ? "Merge when green" : "Ask me"],
  ];
  const stops = green || !merge ? [] : merge.reasons.map(mergeReasonWords);

  if (sendingBack) {
    return (
      <OpenCard title={`Send ${name} back?`} error={error} onClose={onClose} testId="card-send-back">
        <SendBackForm
          busy={busy}
          onCancel={() => setSendingBack(false)}
          onSend={(text) => decide("send_back", () => api.sendBackFactoryItem(itemId, text, at))}
        />
      </OpenCard>
    );
  }
  return (
    <OpenCard
      title={`Merge ${name} into ${base}?`}
      facts={rows}
      error={error}
      onClose={onClose}
      testId="card-merge"
      note={error && green ? <Link onClick={show}>Open the merge</Link> : green ? "Only you can merge" : undefined}
      actions={
        <>
          {green ? (
            <button
              type="button"
              className="btn btn--primary btn--sm"
              disabled={busy}
              onClick={() => void decide("merge", () => api.mergeFactoryItem(itemId, merge?.head ?? "", [], at), mergeRefusalWords)}
            >
              {busy ? "Merging…" : "Merge"}
            </button>
          ) : (
            <button type="button" className="btn btn--primary btn--sm" onClick={show}>
              Open the merge
            </button>
          )}
          <button type="button" className="btn btn--ghost btn--sm" disabled={busy} onClick={() => setSendingBack(true)}>
            Send back…
          </button>
        </>
      }
    >
      {stops.length > 0 && (
        <ul className="dash-card__stops" aria-label="Why it is not ready">
          {stops.map((words) => (
            <li key={words}>{words[0].toUpperCase() + words.slice(1)}</li>
          ))}
        </ul>
      )}
    </OpenCard>
  );
}

/** DCC-FR-GZUK: a Go that needs a choice for a row, which the window has the room for. */
export const goNeedsWindow = (preview: GoPreview, rows: number): boolean => preview.overlaps.length > 0 || rows > 6;

/** DCC-FR-TEVZ: a limit is near from 80% of one of its units. */
export function limitIsNear(spend: Spend | null): boolean {
  const limit = spend?.limit;
  if (!spend || !limit) return false;
  const tokens = spend.tokens.input + spend.tokens.output;
  return (
    (limit.money !== null && (spend.money ?? 0) >= limit.money * 0.8) || (limit.tokens !== null && tokens >= limit.tokens * 0.8)
  );
}

/** DCC-FR-TEVZ, DCC-FR-GZUK. */
export function GoCard({ item, at, state, plan, onShow, onDecided, onClose }: WorkCardProps) {
  const scope = item.go?.scope ?? null;
  const key = JSON.stringify(scope);
  const load = useCallback(
    () => (scope ? api.previewFactoryGo(scope, []) : Promise.reject("unknown_item")),
    // The key names the scope.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [key],
  );
  const preview = useFactoryLoad<GoPreview>("card_go", load, { enabled: scope !== null, key, events: ["factory"] });
  // DCC-FR-TEVZ: the limit of the milestone of the Go, where new runs reach it soon.
  const milestone = plan && scope && "itemId" in scope ? milestoneOf(plan, scope.itemId) : null;
  const loadSpend = useCallback(
    () => (milestone ? api.loadFactorySpend({ kind: "milestone", itemId: milestone }) : Promise.resolve(null)),
    [milestone],
  );
  const spend = useFactoryLoad("card_go_spend", loadSpend, { enabled: milestone !== null, key: milestone ?? "", events: ["factory"] });
  const capacity = useFactoryLoad("card_capacity", api.getGraduationCapacity, { enabled: true, events: ["factory"] });
  const { busy, error, decide } = useDecision(onDecided);
  const [rejecting, setRejecting] = useState(false);
  const now = preview.data;
  const features = useMemo(() => (now ? goFeatures(now, plan) : new Set<string>()), [now, plan]);
  if (!scope || !now) return <Reading title={`Go: ${item.title}?`} error={preview.error} onRetry={preview.refresh} onClose={onClose} />;

  const rows = goRows(now, plan, features);
  const none: ReadonlySet<string> = new Set();
  const seen = seenOf(now, rows, none, features);
  const starts = goStarts(now, rows, none, freeSlots(capacity.data));
  // An item that was approved and changed after that needs a look at each row.
  const changed = rows.some((r) => state?.items.some((i) => i.itemId === r.id && i.approval === "scope_changed"));
  const choose = goNeedsWindow(now, rows.length) || changed;
  const paused = state?.paused != null;
  const give = async () => {
    const answer = await api.goFactory(
      { scope, planRevision: now.planRevision, seen, order: [], hold: [], mergeRule: null },
      at,
    );
    // A Go that stopped in the middle is no decision that is done (CTL-FR-BIEO).
    if (!answer.complete) throw answer.error ?? { code: "go_incomplete", message: "The Go stopped. What is done stays done." };
  };
  return (
    <OpenCard
      title={`Go: ${item.title}?`}
      aside={scope.kind === "package" ? newWorkWords(now.makes) : undefined}
      facts={item.from ? [["From", item.from]] : []}
      error={error}
      onClose={onClose}
      testId="card-go"
      note={rejecting ? undefined : choose ? "Look at each row in the window" : "New items still need your approval"}
      actions={
        // DCC-FR-SEEQ.
        rejecting && item.reject ? (
          <RejectReason
            effect={rejectWords(item)}
            busy={busy}
            onReject={(reason) => void decide("reject", () => api.rejectInboxItem(item.id, item.reject?.basis ?? "", withReason(at, reason)))}
            onCancel={() => setRejecting(false)}
          />
        ) : (
          <>
            {!choose && (
              <button type="button" className="btn btn--primary btn--sm" disabled={busy} onClick={() => void decide("go", give)}>
                {busy ? "Working…" : "Go"}
              </button>
            )}
            <button
              type="button"
              className={choose ? "btn btn--primary btn--sm" : "btn btn--ghost btn--sm"}
              disabled={busy}
              onClick={() => (scope.kind === "package" ? void openProposedGo(scope) : openGo({ scope, name: item.title }))}
            >
              Choose…
            </button>
            {item.reject && (
              <button type="button" className="btn btn--ghost btn--sm" disabled={busy} onClick={() => setRejecting(true)}>
                Reject…
              </button>
            )}
          </>
        )
      }
    >
      <p className="dash-card__text">
        {summaryLine(now, seen, features, starts)}
        {paused && " New runs are paused, so nothing starts until you resume."}
      </p>
      <ul className="dash-card__rows">
        {rows.slice(0, 6).map((row) => {
          // FOR-FR-DITV: the row of a package of a defect is the defect, which has no item yet.
          const label = row.creates?.name ?? (now.makes === "defect" ? item.title : nameOf(plan, state, row.id));
          return (
            <li key={row.id}>
              {!state?.items.some((i) => i.itemId === row.id) ? (
                <span>{label}</span>
              ) : (
                <Link onClick={() => onShow({ kind: "change_request", itemId: row.id })}>{label}</Link>
              )}
              <small>{starts.get(row.id) ? `starts ${starts.get(row.id)}` : ""}</small>
            </li>
          );
        })}
      </ul>
      {limitIsNear(spend.data) && spend.data && (
        <p className="dash-card__text">
          {nameOf(plan, state, milestone ?? "")} spent {spendAmount(spend.data)}, which is near its limit.
        </p>
      )}
      {rows.length > 6 && <p className="dash-card__text">and {rows.length - 6} more</p>}
      {now.overlaps.length > 0 && (
        <p className="dash-card__text">
          {now.overlaps.length} {now.overlaps.length === 1 ? "pair changes" : "pairs change"} the same files.
        </p>
      )}
    </OpenCard>
  );
}

/** DCC-FR-QYYU. */
export function FailedCard({ item, at, state, plan, onShow, onDecided, onClose }: WorkCardProps) {
  const run = useRun(item.runId);
  const { busy, error, decide } = useDecision(onDecided);
  const [asking, setAsking] = useState<"discard" | "send_back" | null>(null);
  const itemId = item.itemId;
  const name = itemId ? nameOf(plan, state, itemId) : item.title;
  if (!run.data) return <Reading title={`${name} failed`} error={run.error} onRetry={run.refresh} onClose={onClose} />;
  const waiting = state && itemId ? waitersOf(state, itemId).map((id) => nameOf(plan, state, id)) : [];
  const hasPull = (state?.items.find((i) => i.itemId === itemId)?.latestRun?.pullRequest ?? null) !== null;
  const open = () => item.runId && onShow({ kind: "run", runId: item.runId, view: "failure" });
  if (asking === "send_back" && itemId) {
    return (
      <OpenCard title={`Send ${name} back?`} error={error} onClose={onClose} testId="card-send-back">
        <SendBackForm
          busy={busy}
          onCancel={() => setAsking(null)}
          onSend={(text) => decide("send_back", () => api.sendBackFactoryItem(itemId, text, at))}
        />
      </OpenCard>
    );
  }
  return (
    <OpenCard
      title={asking === "discard" ? `Discard the run of ${name}?` : `${name} failed`}
      error={error}
      onClose={onClose}
      testId="card-failed"
      actions={
        asking === "discard" ? (
          <>
            <button
              type="button"
              className="btn btn--danger btn--sm"
              disabled={busy}
              autoFocus
              onClick={() => void decide("discard", () => api.discardGraduationRun(item.runId ?? "", at), String)}
            >
              Discard
            </button>
            <button type="button" className="btn btn--ghost btn--sm" disabled={busy} onClick={() => setAsking(null)}>
              Cancel
            </button>
          </>
        ) : (
          <>
            {itemId && (
              <button
                type="button"
                className="btn btn--primary btn--sm"
                disabled={busy}
                onClick={() => void decide("restart", () => api.restartFactoryItem(itemId, at))}
              >
                {busy ? "Starting…" : "Start again"}
              </button>
            )}
            {itemId && hasPull && (
              <button type="button" className="btn btn--ghost btn--sm" disabled={busy} onClick={() => setAsking("send_back")}>
                Send back…
              </button>
            )}
            <button type="button" className="btn btn--ghost btn--sm" onClick={open}>
              Open the run
            </button>
            <OverflowMenu
              floating
              label={`More for ${name}`}
              entries={[{ label: "Discard…", danger: true, onSelect: () => setAsking("discard") }]}
            />
          </>
        )
      }
    >
      <p className="dash-card__text">
        {asking === "discard" ? `The run ends. Its commits stay on the task branch. ${afterDiscard(run.data)}` : failureHeadline(run.data, waiting)}
      </p>
    </OpenCard>
  );
}

/** DIB-FR-NVLC: the title of a cost gate names its scopes. A milestone is found by its name, and another name is a release. */
export function limitScopes(title: string, plan: FactoryPlan | null): { name: string; scope: SpendScope }[] {
  return title.split(", ").map((name) => {
    const milestone = plan?.items.find((i) => i.kind === "milestone" && i.name === name);
    return { name, scope: milestone ? { kind: "milestone", itemId: milestone.id } : { kind: "release", name } };
  });
}

/** DCC-FR-LLJC. */
export function LimitCard({ item, at, state, plan, onDecided, onClose, onLimit }: WorkCardProps & { onLimit: (at: DecisionContext) => void }) {
  const { busy, error, decide } = useDecision(onDecided);
  const { title } = item;
  const load = useCallback(
    () => Promise.all(limitScopes(title, plan).map(async ({ name, scope }) => ({ name, spend: await api.loadFactorySpend(scope) }))),
    [title, plan],
  );
  const spend = useFactoryLoad("card_spend", load, { enabled: true, key: title, events: ["factory"] });
  const running = (state?.items ?? []).filter((i) => i.status === "running").length;
  return (
    <OpenCard
      title="The limit is reached"
      facts={(spend.data ?? limitScopes(title, plan).map(({ name }) => ({ name, spend: null }))).map(
        ({ name, spend: s }): Fact => [name, s ? spendAmount(s) : spend.error ? "Not read" : "Reading…"],
      )}
      error={error}
      onClose={onClose}
      testId="card-limit"
      actions={
        <>
          <button type="button" className="btn btn--primary btn--sm" disabled={busy} onClick={() => onLimit(at)}>
            Raise the limit…
          </button>
          <button
            type="button"
            className="btn btn--ghost btn--sm"
            disabled={busy}
            onClick={() => void decide("resume", () => api.resumeFactory(at))}
          >
            Resume new runs
          </button>
        </>
      }
    >
      <p className="dash-card__text">
        New runs are paused.{" "}
        {running === 0 ? "No run is in flight." : `${running} ${running === 1 ? "run in flight continues" : "runs in flight continue"}.`}
      </p>
    </OpenCard>
  );
}

/** DCC-FR-ZIOD, DPR-FR-LKQE. */
export function FollowUpCard({ item, at, state, plan, onShow, onDecided, onClose, shown = false }: WorkCardProps & { shown?: boolean }) {
  const runId = item.runId ?? "";
  const followUpId = item.proposalRef?.id ?? "";
  const review = useFollowUp({ runId, followUpId, factory: state, plan, at, onDecided });
  const { entry } = review;
  if (!entry) return <Reading title={item.title} error={review.error} onRetry={review.refresh} onClose={onClose} />;
  // The run shows with this follow-up in view.
  const openRun = () => {
    requestTabView(runEntryRequestId(factoryTabId({ kind: "run", runId })), followUpEntryId(followUpId));
    onShow({ kind: "run", runId, view: "run" });
  };
  const read = () => onShow({ kind: "follow_up", runId, followUpId });
  const first = entry.description.split("\n").find((l) => l.trim() !== "" && !l.startsWith("#")) ?? "";
  return (
    <OpenCard
      title={
        <button type="button" className="dash-proposal-card__title" onClick={read}>
          Follow-up: {entry.title}
        </button>
      }
      aside={
        shown ? undefined : (
          <button type="button" className="dash-link" onClick={read}>
            Read it all
          </button>
        )
      }
      lead={first}
      facts={[
        ["From", <Link key="run" onClick={openRun}>{item.itemId ? nameOf(plan, state, item.itemId) : "the run"}</Link>],
        ["Why", entry.reason],
        ["Starts", review.origin ? startWords(review, state, plan) : null],
        // DIB-FR-ZAAZ: only a warning adds something to a proposal.
        ["Look", item.recommendation?.answer === "dismiss" ? item.recommendation.reason : null],
      ]}
      error={review.state.error}
      onClose={onClose}
      testId="card-follow-up"
      actions={
        shown ? (
          <span className="dash-card__note dash-proposal-card__at">Read it and decide at the right.</span>
        ) : review.before ? (
          // DPR-FR-OZTN: the card shows one line, so the author reads a change on the page.
          <>
            <button type="button" className="btn btn--primary btn--sm" onClick={read}>
              Read the change
            </button>
            <span className="dash-card__note">The agent changed the text.</span>
          </>
        ) : (
          <FollowUpActs review={review} />
        )
      }
    />
  );
}
