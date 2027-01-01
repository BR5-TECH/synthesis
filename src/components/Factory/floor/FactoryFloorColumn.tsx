/**
 * The docked discussion column of each Factory tab (`FFL-factory-floor.md`).
 *
 * The column is the discussion column of `DDS-task-discussion.md`
 * (FFL-FR-KCTY), so its messages, composer, question sets, voice area, and
 * tail following are those of each other column. It adds the header that
 * names the agent (FFL-FR-KFHW), a second view where the host has one
 * (FFL-FR-ECZA), the subject of the next message (FFL-FR-FKUE), and the cards of
 * the proposals below an agent comment (`useFactoryCards.tsx`). It offers no
 * control that approves, starts, merges, or raises a limit on behalf of the
 * agent (FFL-FR-SBBE).
 */
import { useCallback, useEffect, useMemo, useState, type ReactNode } from "react";

import * as api from "../../../api";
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
import type { Discussion, FactoryDiscussionTarget, FactorySelection, ProposalUpdateCounts } from "../../../types";
import { NewestProposalContext } from "../../MapPlanProposal/Entry";
import { DiscussionColumn, discussionsLoadFailures } from "../../TaskDiscussion/DiscussionColumn";
import type { HunkOpening } from "../../TaskDiscussion/OpenDiscussion";
import { useIsEmbedded } from "../../TaskDiscussion/embeddedSurface";
import { CommentExtrasProvider } from "../../TaskDiscussion/stream/commentExtras";
import { ComposerPlaceholderContext } from "../../discussion/composerPlaceholder";
import { SubjectChip } from "../../discussion/SubjectChip";
import { nicknameOf } from "../../Editor/hld/useHldProject";
import { useFactoryLoad } from "../useFactoryLoad";
import { askAbout, slotOf } from "./floorModel";
import { useFactoryCards } from "./useFactoryCards";

export interface FactoryFloorColumnProps {
  target: FactoryDiscussionTarget;
  /** The rail of this column: the discussion it shows, and its opening composer. */
  column: ColumnKey;
  selection: FactorySelection;
  /** FFL-FR-FKUE: the name of what is selected in the surface, or null. */
  about: string | null;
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
}

/** The session key of the unsent first message of a surface. */
export function openingKey(target: FactoryDiscussionTarget): string {
  return `factory-opening:${target.surface}:${target.subject ?? ""}`;
}

/** DSD-FR-YRMU: in the side of the Dashboard a Factory tab has no column, and opens no discussion. */
export function FactoryFloorColumn(props: FactoryFloorColumnProps) {
  return useIsEmbedded() ? null : <OpenColumn {...props} />;
}

function OpenColumn({
  target,
  column,
  selection,
  about,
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
}: FactoryFloorColumnProps) {
  const [view, setView] = useState<"discussion" | "second">("discussion");
  // FFL-FR-GOPF / CMS-FR-JDDO: each comment carries the selection of the host surface.
  const [dropped, setDropped] = useState<string | null>(null);
  // The chip that the author removed comes back when another subject was chosen.
  useEffect(() => setDropped((held) => (held === about ? held : null)), [about]);
  const carries = about === null || dropped !== about;
  const sent = useMemo(() => (carries ? selection : {}), [carries, selection]);
  const discussions = useDiscussions(target, true, undefined, { selection: sent });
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

  // HLE-FR-TVLF: a request that another surface left for this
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

  const factory = state.data;
  // MPV-FR-DXRP: the comment that carries each proposal last.
  const comments = threads.find((t) => t.id === shownThread)?.comments;
  const newestProposals = useMemo(() => {
    const newest = new Map<string, ProposalUpdateCounts | undefined>();
    for (const a of (comments ?? []).flatMap((c) => c.attachments)) if (a.kind === "mapPlanProposal") newest.set(a.proposalId, a.update);
    return newest;
  }, [comments]);
  const extras = useFactoryCards({
    thread: shownThread,
    surface: target.surface,
    factory,
    plan: plan.data,
    onDiscuss: seedComposer,
    onChanged: state.refresh,
  });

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
            {nickname ?? "No agent"}
          </span>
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
      </div>
      {view === "second" && secondView?.content}
      <ComposerPlaceholderContext.Provider value={askAbout(subject)}>
      <CommentExtrasProvider value={extras}>
      <NewestProposalContext.Provider value={newestProposals}>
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
          composerAccessory={
            <>
              {about !== null && carries && <SubjectChip label={about} onRemove={() => setDropped(about)} />}
              {accessory?.(threads, shownThread)}
            </>
          }
          loadFailures={discussionsLoadFailures(discussions)}
        />
      </NewestProposalContext.Provider>
      </CommentExtrasProvider>
      </ComposerPlaceholderContext.Provider>
    </div>
  );
}
