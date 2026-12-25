/**
 * The docked Factory discussion column (`FFL-factory-floor.md`): the Factory
 * Floor of the Dashboard, and the column of each other Factory surface.
 *
 * The column is the discussion column of `DDS-draft-discussion.md`
 * (FFL-FR-KCTY), so its messages, composer, question sets, voice area, and
 * tail following are those of each other column. It adds the header that
 * names the agent of the role slot (FFL-FR-KFHW), a second view where the host
 * has one (FFL-FR-ECZA), the Sees line (FFL-FR-MSIG, FFL-FR-FKUE), and what it
 * draws below an agent comment: a queue proposal card (FFL-FR-KHTZ), a focus
 * proposal card (FFL-FR-NFED), a start
 * proposal card (FFL-FR-MFIK), a pause state row (FFL-FR-OWSW), and the line of a plan proposal that adds an item
 * (FFL-FR-UJEJ). It offers no control that approves, starts, merges, or raises
 * a limit on behalf of the agent (FFL-FR-SBBE).
 */
import { useCallback, useEffect, useMemo, useState, useSyncExternalStore, type ReactNode } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";

import * as api from "../../../api";
import { onFactoryChanged } from "../../../factoryEvents";
import { identityBlockFor } from "../../../hooks/useComments";
import { useDiscussions } from "../../../hooks/useDiscussions";
import { logInfo, logWarn } from "../../../logging";
import { useProjectAgents } from "../../../state/agentRegistry";
import { focusDiscussion, requestPendingFocus } from "../../../state/discussionFocus";
import { getDiscussionSession, setComposerBody } from "../../../state/discussionSession";
import { useRailSelection, type ColumnKey } from "../../../state/discussionColumn";
import { factoryErrorCode } from "../../../state/factoryErrors";
import { loadFactoryPlan } from "../../../state/factoryPlan";
import { takeFactoryPost, useFactoryPostVersion } from "../../../state/factoryPosts";
import type { FocusProposal } from "../../../types/factoryBrief";
import type { Comment, Discussion, FactoryDiscussionTarget, FactorySeesEntry, FactorySelection } from "../../../types";
import { DiscussionColumn, discussionsLoadFailures } from "../../DraftDiscussion/DiscussionColumn";
import type { HunkOpening } from "../../DraftDiscussion/OpenDiscussion";
import { CommentExtrasProvider } from "../../DraftDiscussion/stream/commentExtras";
import { ComposerPlaceholderContext } from "../../discussion/composerPlaceholder";
import { nicknameOf } from "../../Editor/hld/useHldEditor";
import { useMapPlan } from "../../MapPlanProposal/host";
import { SeesLine, useFactorySees } from "../../Roadmap/SeesLine";
import { taskLabels } from "../tabs/tabModel";
import { useFactoryLoad } from "../useFactoryLoad";
import { addsPlanItem, askAbout, planProposalIds, PROPOSED_LINE, reportsPause, pausedBy, ROLE_WORDS, slotOf } from "./floorModel";
import { openSeesEntry } from "./openSeesEntry";
import { PauseRow } from "./PauseRow";
import { QueueProposalCard } from "./QueueProposalCard";
import { FactoryBrief } from "./FactoryBrief";
import { FocusProposalCard } from "./FocusProposalCard";
import { RunStartCard } from "./RunStartCard";

/** FFL-FR-VFDN, FFL-FR-AGJN: the view of the brief that is saved per project. */
export interface FloorBriefView {
  briefFolded: boolean;
  setBriefFolded: (folded: boolean) => void;
  briefSetupDismissed: boolean;
  dismissBriefSetup: () => void;
}

export interface FactoryFloorColumnProps {
  target: FactoryDiscussionTarget;
  /** The rail of this column: the discussion it shows, and its opening composer. */
  column: ColumnKey;
  selection: FactorySelection;
  /** RMP-FR-OHTM: what the surface knows itself, while the context read refuses. */
  fallbackSees: FactorySeesEntry[];
  hidden: boolean;
  focusSignal: number;
  /** The word of the subject in the column's own sentences. */
  noun: string;
  ownerLabel: string;
  /** FFL-FR-AUNT: the subject that the placeholder asks about. */
  subject: string;
  testId: string;
  /** FFL-FR-ECZA: a second view of the same discussion, which the host owns. */
  secondView?: { label: string; content: ReactNode };
  /** The discussion the column shows first, where the host knows it. */
  initialThreadId?: string;
  /** FRT-FR-BJLJ: what the composer carries, from the threads of the column. */
  accessory?: (threads: readonly Discussion[], selected: string | null) => ReactNode;
  /** CRA-FR-MBBV: a text that the composer takes, once for each nonce. Nothing is sent. */
  seed?: { text: string; nonce: number } | null;
  /** RCT-FR-RWLK: a text that the column posts to the agent, once for each nonce. */
  post?: { text: string; nonce: number } | null;
  /** RCT-FR-RWLK: the post of `post` settled, sent or refused. */
  onPosted?: () => void;
  /** RCT-FR-QNMB: the hunk a new discussion is about, on the terms of PCR-FR-HDMC. */
  openingHunk?: HunkOpening | null;
  onCancelHunk?: () => void;
  /** RCT-FR-QNMB: the discussion of a hunk was opened. */
  onOpened?: (discussion: Discussion) => void;
  /** FFL-FR-VFDN: the column shows the brief above its thread. */
  brief?: FloorBriefView;
}

/** FFL-FR-LFSD: the issue of another project, in the browser. The log holds no address. */
function openWebLink(url: string): void {
  void openUrl(url).catch(() => logWarn(["frontend"], "external blocker not opened", {}));
}

/** The session key of the unsent first message of a surface. */
export function openingKey(target: FactoryDiscussionTarget): string {
  return `factory-opening:${target.surface}:${target.subject ?? ""}`;
}

export function FactoryFloorColumn({
  target,
  column,
  selection,
  fallbackSees,
  hidden,
  focusSignal,
  noun,
  ownerLabel,
  subject,
  testId,
  secondView,
  initialThreadId,
  accessory,
  seed = null,
  post = null,
  onPosted,
  openingHunk = null,
  onCancelHunk,
  onOpened,
  brief,
}: FactoryFloorColumnProps) {
  const [view, setView] = useState<"discussion" | "second">("discussion");
  // FFL-FR-GOPF / CMS-FR-JDDO: each comment carries the selection of the host surface.
  const discussions = useDiscussions(target, true, undefined, { selection });
  const threads = useMemo(() => discussions.discussions.map((d) => d.thread), [discussions.discussions]);
  const [selected, setSelected] = useRailSelection(column);
  const state = useFactoryLoad("factory_state", api.getFactoryState, { enabled: true, events: ["factory"] });
  const plan = useFactoryLoad("factory_plan", loadFactoryPlan, { enabled: true, events: ["factory"] });
  const agents = useProjectAgents();
  const identityBlock = identityBlockFor(discussions.identityError);
  const shownThread = selected ?? initialThreadId ?? threads[0]?.id ?? null;
  const opening = openingKey(target);
  const targetKey = `${target.surface}:${target.subject ?? ""}`;
  const { retryLoad } = discussions;

  // FFL-FR-FKUE: the Sees line is read again on each `"factory changed"`.
  const [revision, setRevision] = useState(0);
  useEffect(() => {
    const pending = onFactoryChanged(() => setRevision((n) => n + 1));
    return () => void pending.then((un) => un()).catch(() => {});
  }, []);
  const sees = useFactorySees(target, selection, fallbackSees, revision);

  // FFL-FR-WCIE / FFL-FR-NPYF: the column opens the discussion of its target.
  useEffect(() => {
    let live = true;
    Promise.resolve()
      .then(() => api.openFactoryDiscussion(target))
      .then(
        (discussion) => {
          logInfo(["frontend"], "factory discussion opened", { surface: target.surface, outcome: "opened" });
          if (!live) return;
          if (selected === null && !initialThreadId) setSelected(discussion.id);
          retryLoad();
        },
        (e: unknown) => {
          logWarn(["frontend"], "factory discussion not opened", { surface: target.surface, outcome: factoryErrorCode(e) });
        },
      );
    return () => {
      live = false;
    };
    // The target names the discussion; the rest is read once.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [targetKey]);

  // RMP-FR-HUZJ: Discuss shows the discussion view.
  useEffect(() => {
    if (focusSignal > 0) setView("discussion");
  }, [focusSignal]);

  // CRA-FR-MBBV / FFL-FR-ZZHR: a text goes into the composer of the shown thread, or of the first message.
  const seedComposer = useCallback(
    (text: string) => {
      setComposerBody(shownThread ?? opening, text);
      setView("discussion");
      // The column already shows the thread, so focus it at once; a column that mounts later takes the request.
      if (shownThread && focusDiscussion(shownThread, "composer") === "closed") requestPendingFocus(shownThread, "composer");
    },
    [shownThread, opening],
  );
  const nonce = seed?.nonce ?? 0;
  useEffect(() => {
    if (seed) seedComposer(seed.text);
    // The nonce names the seed.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [nonce]);

  // RCT-FR-RWLK: the host posts a request to the agent of the slot.
  const send = (text: string) => {
    const done = shownThread
      ? discussions.reply(shownThread, text, [], [])
      : discussions.open(text, [], null).then((d) => setSelected(d.id));
    return Promise.resolve(done).catch((e: unknown) => {
      logWarn(["frontend"], "factory discussion post failed", { surface: target.surface, outcome: factoryErrorCode(e) });
      // The text is not lost: it waits in the composer, after what the author typed there.
      const place = shownThread ?? opening;
      const typed = getDiscussionSession(place).body.trim();
      setComposerBody(place, typed ? `${typed}\n\n${text}` : text);
    });
  };
  const postNonce = post?.nonce ?? 0;
  useEffect(() => {
    if (!post) return;
    void send(post.text).finally(() => onPosted?.());
    // The nonce names the post.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [postNonce]);

  // HLE-FR-TVLF / FFL-FR-VDUV: a request that another surface left for this
  // column. It waits until the discussion of the target is known, so it goes
  // into the thread that the column shows and opens no second one.
  const postVersion = useFactoryPostVersion();
  const settled = shownThread !== null;
  useEffect(() => {
    if (!settled) return;
    const text = takeFactoryPost(target);
    if (text === null) return;
    setView("discussion");
    void send(text);
    // The version and the settled thread name the request.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [postVersion, settled, targetKey]);

  // FFL-FR-UJEJ: the plan proposals of the shown thread, as the review of
  // MPV-map-proposal-review.md reads them for their summary rows.
  const { store: reviews } = useMapPlan();
  const reviewSnapshot = useSyncExternalStore(reviews.subscribe, reviews.snapshot, reviews.snapshot);
  const shownProposals = shownThread ? reviewSnapshot.proposals.get(shownThread) : null;
  const adding = useMemo(
    () => new Set((shownProposals ?? []).filter(addsPlanItem).map((p) => p.id)),
    [shownProposals],
  );

  const factory = state.data;
  const labels = useMemo(() => (factory ? taskLabels(factory, plan.data) : new Map<string, string>()), [factory, plan.data]);
  const label = useCallback(
    (id: string) => {
      const short = labels.get(id);
      const name = plan.data?.byId.get(id)?.name;
      return short && short !== id ? short : (name ?? id);
    },
    [labels, plan.data],
  );
  const refreshState = state.refresh;
  const [focusProposal, setFocusProposal] = useState<FocusProposal | null>(null);

  const extras = useCallback(
    (comment: Comment): ReactNode => {
      const cards = (factory?.queueProposals ?? []).filter((p) => p.commentRef === comment.id);
      const starts = comment.attachments.flatMap((a) => (a.kind === "runStartProposal" ? [a.itemIds] : []));
      const pause = reportsPause(comment);
      const proposes = planProposalIds(comment).some((id) => adding.has(id));
      const focus = focusProposal?.commentRef === comment.id ? focusProposal : null;
      if (cards.length === 0 && starts.length === 0 && !pause && !proposes && !focus) return null;
      return (
        <>
          {cards.map((proposal) => (
            <QueueProposalCard
              key={proposal.id}
              proposal={proposal}
              planRevision={factory?.planRevision ?? proposal.planRevision}
              plan={plan.data}
              label={label}
              surface={target.surface}
              onDiscuss={seedComposer}
              onDecided={refreshState}
            />
          ))}
          {focus && <FocusProposalCard key={focus.id} proposal={focus} label={label} onDecided={() => setFocusProposal(null)} />}
          {starts.map((itemIds) => (
            <RunStartCard
              key={itemIds.join(" ")}
              itemIds={itemIds}
              factory={factory}
              label={label}
              surface={target.surface}
              onDiscuss={seedComposer}
            />
          ))}
          {proposes && (
            <p className="fac-floor__proposed" data-testid="floor-proposed-line">
              {PROPOSED_LINE}
            </p>
          )}
          {pause && <PauseRow by={pausedBy(comment)} paused={factory?.paused ?? null} onResumed={refreshState} />}
        </>
      );
    },
    [factory, plan.data, label, target.surface, seedComposer, refreshState, adding, focusProposal],
  );

  // FFL-FR-KFHW: the agent of the slot, by `roles` of the Factory state.
  const slot = slotOf(target.surface);
  const agentId = factory?.roles[slot] ?? null;
  // The registry of the shell, or the roster that the column read itself.
  const nickname = nicknameOf(agents.length > 0 ? agents : discussions.agents, agentId);

  return (
    <div className="rmp-column fac-floor" hidden={hidden} data-testid={testId}>
      <div className="rmp-column__head">
        <div className="fac-floor__head">
          <span className="fac-floor__agent" data-testid={`${testId}-agent`}>
            {nickname ? `@${nickname}` : "No agent"}
          </span>
          <span className="fac-floor__role">· {ROLE_WORDS[slot]}</span>
          {secondView && (
            <div className="rmp-column__views fac-floor__views" role="tablist" aria-label="Column view">
              {(["discussion", "second"] as const).map((v) => (
                <button
                  key={v}
                  type="button"
                  role="tab"
                  aria-selected={view === v}
                  className="rmp-column__view"
                  onClick={() => setView(v)}
                >
                  {v === "discussion" ? "Discussion" : secondView.label}
                </button>
              ))}
            </div>
          )}
        </div>
        <SeesLine entries={sees} testId={`${testId}-sees`} onOpen={(entry) => void openSeesEntry(entry)} />
      </div>
      {brief && (
        <FactoryBrief
          factory={factory}
          plan={plan.data}
          label={label}
          folded={brief.briefFolded}
          onFolded={brief.setBriefFolded}
          setupDismissed={brief.briefSetupDismissed}
          onDismissSetup={brief.dismissBriefSetup}
          nicknameOf={(id) => nicknameOf(agents.length > 0 ? agents : discussions.agents, id)}
          onOpenExternal={openWebLink}
          onFocusProposal={setFocusProposal}
        />
      )}
      {view === "second" && secondView?.content}
      <ComposerPlaceholderContext.Provider value={askAbout(subject)}>
      <CommentExtrasProvider value={extras}>
        <DiscussionColumn
          hidden={view !== "discussion"}
          column={column}
          target={target}
          noun={noun}
          material={noun}
          testId={`${testId}-column`}
          discussions={threads}
          selectedThreadId={shownThread}
          onSelectThread={setSelected}
          identity={discussions.identity}
          identityBlock={identityBlock ? { message: identityBlock.message, route: identityBlock.route } : null}
          agents={discussions.agents}
          onReply={discussions.reply}
          onSetResolved={discussions.setResolved}
          errors={discussions.errors}
          blocked={false}
          anchor={null}
          openingHunk={openingHunk}
          onCancelHunk={onCancelHunk}
          onOpenDiscussion={(request) => discussions.open(request.body, request.attachments, null)}
          onOpened={(created) => {
            logInfo(["frontend"], "factory discussion opened", { surface: target.surface, outcome: "created" });
            requestPendingFocus(created.id, "composer");
            setSelected(created.id);
            onOpened?.(created);
          }}
          ownerLabel={ownerLabel}
          focusSignal={focusSignal}
          opening={{ placeholder: askAbout(subject), sessionKey: opening }}
          composerAccessory={accessory ? accessory(threads, shownThread) : undefined}
          loadFailures={discussionsLoadFailures(discussions)}
        />
      </CommentExtrasProvider>
      </ComposerPlaceholderContext.Provider>
    </div>
  );
}
