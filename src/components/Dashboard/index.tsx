/**
 * The Dashboard (`DSH-dashboard.md`): one conversation of the author with the
 * default agent. The line on top shows the state of the project
 * (`PRL-project-line.md`), the marks at the left are the way back
 * (`TLN-dashboard-timeline.md`), and the side at the right shows the thing that
 * the talk is about (`DSD-dashboard-side.md`).
 *
 * The page holds no timer. It looks at the age of the last message when it
 * shows and when the window gets the focus (DSH-FR-HELS).
 */
import { useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";

import * as api from "../../api";
import { listenProject } from "../../projectEvents";
import { logDebug, logInfo, logWarn } from "../../logging";
import { subscribeDashboardRequests, takeDashboardRequest, useConversationSearch } from "../../state/dashboardRequests";
import { noteConversationRead, useDashboardView, type SideThing } from "../../state/dashboardView";
import { useDefaultAgentName } from "../../state/defaultAgentName";
import { focusDiscussion, requestPendingFocus } from "../../state/discussionFocus";
import { getDiscussionSession, setComposerBody, useDiscussionSessionPart } from "../../state/discussionSession";
import type { EditSessionStore } from "../../state/editSessions";
import { factoryErrorCode } from "../../state/factoryErrors";
import { routeFactory, type FactoryRoute, type FactoryRouteTargets } from "../../state/factoryRoutes";
import { factoryTabRoutes, openFactoryTab, recordHldRequest } from "../../state/factoryTabs";
import { setMessageSubject, type MessageSubject } from "../../state/messageSubject";
import { isWatched, newMessages, type NewMessages } from "../../state/newMessages";
import { useQuestionSet } from "../../state/questionSets";
import { requestProjectView } from "../../state/editorViews";
import type { FactoryItem, InboxItem } from "../../types";
import type { DecisionContext, DecisionEntry, TimelineDay, Topic } from "../../types/conversation";
import { featureComponents, inComponent, spendAmount } from "../Factory/factoryModel";
import { useWidget } from "../dashboardWidget";
import { ProjectLine, type LimitAsked } from "./line/ProjectLine";
import { projectLine, unnamedRequests } from "./line/projectLineModel";
import { useTaskNames } from "../Factory/tabs/useTaskTitles";
import type { TaskMark } from "./line/projectLineModel";
import { ConflictPanel } from "../Conflicts/ConflictPanel";
import { headOf } from "../Conflicts/model";
import { useConflictAgent } from "../Conflicts/useConflictAgent";
import { conflictOpener, showConflicts } from "../../state/conflictRoutes";
import { useConflicts } from "../../state/conflicts";
import { askDriftFocus, endDriftPlan, useDriftGone, waitsForPlan } from "../../state/driftChecks";
import { DriftPage } from "../Drift/DriftPage";
import { focusStopOr } from "./line/lineFocus";
import { AllFeatures } from "./side/AllFeatures";
import { featureGroups, type FeatureRow } from "./side/featuresModel";
import { ImplementationQueue } from "./side/ImplementationQueue";
import { workQueue, type WorkQueueInput } from "./side/queueModel";
import { DocumentPager, documentsWith } from "./side/DocumentPager";
import { DocumentView } from "./side/DocumentView";
import { goneFromPlan, useFileGone } from "./side/useGone";
import { milestoneFact, MilestoneView } from "./side/MilestoneView";
import { useMapPlan } from "../MapPlanProposal";
import { FollowUpPage } from "./proposal/FollowUpPage";
import { countsOf, headOf as workOf } from "./proposal/proposalModel";
import { ProposalPage } from "./proposal/ProposalPage";
import { Side, tabOf } from "./side/Side";
import { hasNoCard } from "./side/waitsModel";
import { WaitsList } from "./side/WaitsList";
import { ConversationView } from "./talk/ConversationView";
import { Changes, CutLine, decisionOf, FirstText, StillOpen, topicOfSet } from "./talk/RestParts";
import {
  changeRows,
  cutAfterPause,
  cutValue,
  dayWords,
  firstShown,
  headingOf,
  planUpdateRequest,
  readCut,
  type ChangeRow,
  createdDocuments,
} from "./talk/talkModel";
import { TIMELINE_CHANGED, useConversation } from "./talk/useConversation";
import { Unanswered } from "./talk/Unanswered";
import { useDropTopic } from "./talk/useDropTopic";
import { useSayIn } from "./talk/useSayIn";
import { Timeline } from "./timeline/Timeline";
import { selectionOf } from "./tabSubject";
import { useCardHost } from "./useCardHost";
import { scrollToMessage, showQuestions } from "./talk/scrollToMessage";
import { useLostFocus } from "./useLostFocus";
import { FACTORY_ERROR_TEXT, TOPICS_CHANGED, useDashboardData, useOpenTopics, useSpend } from "./useDashboardData";

const pad = (n: number) => String(n).padStart(2, "0");
const localDate = (now: Date) => `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`;

export interface DashboardProps {
  sessions: EditSessionStore;
  /** Open a project file in its tab, by its project-relative path. */
  onOpenFile: (path: string) => void;
  onOpenRun: (runId: string) => void;
  onOpenRuns: () => void;
  /** MDL-FR-JIKK: the Map tab on its Delivery lens, with one item selected or none. */
  onShowDeliveryItem: (itemId: string | null) => void;
  onOpenNotes?: () => void;
  /** CVP-FR-54: show another discussion in its own place. */
  onRevealDiscussion?: (discussionId: string) => void;
  onOpenSettings?: () => void;
  projectKey?: string;
  /** The clock of the page. A test gives its own. */
  clock?: () => Date;
}

const systemClock = () => new Date();

export function Dashboard({
  sessions,
  onOpenFile,
  onOpenRun,
  onOpenRuns,
  onShowDeliveryItem,
  onOpenNotes,
  onRevealDiscussion,
  onOpenSettings,
  projectKey,
  clock = systemClock,
}: DashboardProps) {
  const agent = useDefaultAgentName();
  const view = useDashboardView(projectKey);
  const data = useDashboardData();
  const conversation = useConversation();
  const timeline = useWidget<TimelineDay[]>("timeline", api.loadConversationTimeline, FACTORY_ERROR_TEXT);
  const { topics: openTopics, refresh: refreshTopics } = useOpenTopics();
  const dropTopic = useDropTopic(refreshTopics);
  const search = useConversationSearch();
  const [now, setNow] = useState(clock);
  const [opened, setCurrent] = useState<{ inboxId: string; title: string; at: number } | null>(null);
  const [readAt, setReadAt] = useState<string | null>(null);
  const [away, setAway] = useState(false);
  /** The messages that the author sent from this page. */
  const [sent, setSent] = useState(0);
  const [gone, setGone] = useState<string | null>(null);
  const [limitAsked, setLimitAsked] = useState<LimitAsked>({ n: 0 });
  const page = useRef<HTMLDivElement>(null);
  /** DSD-FR-FXZT: WebKit gives a clicked button no focus, so the page remembers it. */
  const clicked = useRef<HTMLElement | null>(null);
  const lostFocus = useRef<() => void>(() => {});
  useLostFocus(page, clicked, lostFocus);

  const { refresh: refreshTimeline } = timeline;
  useEffect(() => {
    refreshTimeline();
    const pending = [
      listenProject(TIMELINE_CHANGED, () => refreshTimeline()),
      listenProject(TOPICS_CHANGED, () => refreshTimeline()),
    ];
    return () => pending.forEach((p) => void p.then((un) => un()).catch(() => {}));
  }, [refreshTimeline]);

  // ---- the conversation and its cut ----
  const thread = conversation.thread;
  const comments = useMemo(() => thread?.comments ?? [], [thread]);
  const answering = useDiscussionSessionPart(thread?.id ?? "", "turns").turns.length > 0;
  const cut = useMemo(() => readCut(view.cutAt), [view.cutAt]);
  const visibleFrom = firstShown(comments, cut);
  const last = comments[comments.length - 1] ?? null;
  // TPL-FR-FACI: a message of the author has the topic of the answer that follows it.
  const readTopic = useMemo(() => {
    const at = readAt === null ? -1 : comments.findIndex((c) => c.createdAt === readAt);
    if (at < 0) return null;
    return (comments[at].author.kind === "human" ? comments.slice(at + 1).find((c) => c.author.kind !== "human") : comments[at])?.topicId ?? null;
  }, [comments, readAt]);

  /** DSH-FR-NLRW: what was new when the page showed, or its window got the focus. */
  const [arrived, setArrived] = useState<NewMessages | null>(null);
  // The answer of the author ends it.
  const fresh = useMemo(() => {
    const from = arrived ? comments.findIndex((c) => c.id === arrived.from) : -1;
    return from >= 0 && comments.slice(from).every((c) => c.author.kind !== "human") ? arrived : null;
  }, [arrived, comments]);

  const { setCut, ready, conversationReadAt } = view;
  const lookAtPause = useCallback(() => {
    const at = clock();
    setNow(at);
    if (!ready || conversation.later > 0) return;
    const found = newMessages(comments, conversationReadAt);
    if (found) {
      logInfo(["frontend"], "new messages of the agent are shown", { count: found.count });
      setArrived(found);
    }
    // DSH-FR-LKHX: the look comes first, because it reads what was seen before.
    if (last && isWatched()) noteConversationRead(last.createdAt);
    const next = cutAfterPause(cut, comments, at.getTime(), answering, found?.from ?? null);
    if (!next) return;
    logInfo(["frontend"], "dashboard conversation cut", { cause: "pause" });
    setCurrent(null);
    setCut(cutValue(next));
  }, [clock, ready, conversation.later, conversationReadAt, cut, comments, last, answering, setCut]);
  const look = useRef(lookAtPause);
  look.current = lookAtPause;
  // DSH-FR-HELS: when the page shows, and when the window gets the focus.
  const known = last !== null && ready;
  useEffect(() => {
    if (known) look.current();
  }, [known]);
  const lastAt = known ? (last?.createdAt ?? null) : null;
  useEffect(() => {
    if (lastAt !== null && isWatched()) noteConversationRead(lastAt);
  }, [lastAt]);
  useEffect(() => {
    const onFocus = () => look.current();
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, []);

  const showEarlier = () => {
    if (!last) return;
    logInfo(["frontend"], "dashboard conversation opened again", {});
    // DSH-FR-IVLU: the last message before the cut stays in view.
    const keep = comments[visibleFrom - 1]?.id ?? null;
    setCut(cutValue({ shownUpTo: last.id }));
    requestAnimationFrame(() => {
      if (keep) scrollToMessage(page.current, thread?.id ?? "", keep);
    });
  };

  // DCC-FR-UOJW, DCC-FR-PBFN: the decided line, or the card of a comment, stands in place of the current card.
  const current = useMemo(() => {
    if (!opened) return null;
    const second = Math.floor(opened.at / 1000) * 1000;
    const decided = conversation.entries.some((e) => e.inboxId === opened.inboxId && Date.parse(e.at) >= second);
    const shown = comments
      .slice(visibleFrom)
      .some((c) => c.attachments.some((a) => a.kind === "decisionCards" && a.items.some((i) => i.inboxId === opened.inboxId)));
    return decided || shown ? null : opened;
  }, [opened, conversation.entries, comments, visibleFrom]);
  const cutTime = cut && "at" in cut ? Date.parse(cut.at) : null;
  const decidedHere = conversation.entries.some(
    (e) => e.discussionId === thread?.id && e.inboxId && (cutTime === null || Date.parse(e.at) > cutTime),
  );
  // DSH-FR-RDFH.
  const rest = visibleFrom >= comments.length && current === null && !decidedHere && !answering;

  // ---- the agent, the composer, and the side ----
  const threadId = thread?.id ?? null;
  const focusComposer = useCallback(() => {
    // A page that just mounted has no composer yet, so the request waits for it.
    if (threadId && focusDiscussion(threadId, "composer") === "closed") requestPendingFocus(threadId, "composer");
  }, [threadId]);
  lostFocus.current = focusComposer;
  const quote = useCallback(
    (text: string) => {
      if (!threadId) return;
      const typed = getDiscussionSession(threadId).body.trim();
      setComposerBody(threadId, typed ? `${typed}\n\n${text}` : text);
      focusComposer();
    },
    [threadId, focusComposer],
  );
  const askAbout = (subject: MessageSubject) => {
    setMessageSubject(subject);
    focusComposer();
  };
  /** DPR-FR-KDNW: a part of a proposal, or a follow-up, is the subject of the next message. */
  const discussPart = (name: string) =>
    askAbout({ label: name, quote: { text: "", from: `About ${name}, in ${sideName}` } });
  const { openSide } = view;
  const show = useCallback((thing: SideThing) => openSide(thing), [openSide]);
  const askLimit = useCallback((at: DecisionContext) => setLimitAsked((held) => ({ n: held.n + 1, at })), []);
  // DSH-FR-KZMY: the visit ends when the author posts, decides, or leaves.
  const briefAt = useRef<string | null>(null);
  const brief = data.brief.state.data;
  useEffect(() => {
    if (brief) briefAt.current = clock().toISOString();
  }, [brief, clock]);
  const markSeen = useCallback(() => {
    const at = briefAt.current;
    if (!at) return;
    briefAt.current = null;
    api.markFactoryBriefSeen(at).catch((e: unknown) => {
      logWarn(["frontend"], "the visit was not marked", { code: factoryErrorCode(e) });
    });
  }, []);
  useEffect(() => markSeen, [markSeen]);

  // DSH-FR-KZMY, DCC-FR-BRCY: a decision ends the visit, and the focus goes to the composer.
  const decided = useCallback(() => {
    markSeen();
    focusComposer();
  }, [markSeen, focusComposer]);
  const { discussions } = conversation;
  const ask = useCallback(
    (text: string) => {
      if (!threadId) return;
      void discussions.reply(threadId, text, [], []).catch((e: unknown) => {
        logWarn(["frontend"], "a question was not sent", { code: factoryErrorCode(e) });
        // The text is not lost: it waits in the composer.
        setComposerBody(threadId, text);
      });
    },
    [threadId, discussions],
  );
  /** DPR-FR-WVMJ: a message to the agent in the discussion that holds the shown proposal. */
  const sayIn = useSayIn(agent, discussions.agents, threadId, ask);
  const shownSide = view.side;
  const host = useCardHost({
    conversation,
    data,
    onDecided: decided,
    sessions,
    agents: conversation.discussions.agents,
    shown: view.side?.kind === "document" ? view.side.path : null,
    onShow: show,
    onLimit: askLimit,
    onDiscuss: quote,
    onSay: sayIn,
    shownProposal:
      shownSide?.kind === "proposal" ? shownSide.proposalId : shownSide?.kind === "follow_up" ? `${shownSide.runId} ${shownSide.followUpId}` : null,
    shownDrift: shownSide?.kind === "drift" ? shownSide.checkId : null,
  });

  // ---- requests of other surfaces ----
  const { reach, toNewest } = conversation;
  const laterRef = useRef(conversation.later);
  laterRef.current = conversation.later;
  const goTo = useCallback(
    async (commentId: string) => {
      const found = await reach(commentId);
      logInfo(["frontend"], "dashboard conversation goes to a message", { found });
      if (!found) return;
      if (last) setCut(cutValue({ shownUpTo: last.id }));
      setAway(true);
      requestAnimationFrame(() => {
        const place = scrollToMessage(page.current, threadId ?? "", commentId);
        if (!place) return;
        // At the foot of the newest part there is no way back to offer.
        if (place.foot && laterRef.current === 0) setAway(false);
        place.message.setAttribute("data-found", "true");
        place.message.addEventListener("animationend", () => place.message.removeAttribute("data-found"), { once: true });
      });
    },
    [reach, last, setCut, threadId],
  );
  const backToToday = () => {
    setAway(false);
    toNewest();
    requestAnimationFrame(() => {
      const list = page.current?.querySelector<HTMLElement>(".comment-card__messages");
      if (list) list.scrollTop = list.scrollHeight;
    });
  };
  useEffect(() => {
    if (!threadId || !ready) return;
    const take = () => {
      const request = takeDashboardRequest();
      if (request?.kind === "comment") void goTo(request.commentId);
      else if (request?.kind === "ask") {
        ask(request.text);
        focusComposer();
      }
      else if (request?.kind === "waits") openSide({ kind: "waits" });
      else if (request?.kind === "thing") openSide(request.thing);
      else if (request?.kind === "conflicts") {
        openSide({ kind: "conflicts" });
        // A page behind another tab takes no focus, and this request brings it to the front.
        if (request.compose) requestAnimationFrame(focusComposer);
      }
      else if (request?.kind === "composer") requestAnimationFrame(focusComposer);
    };
    take();
    return subscribeDashboardRequests(take);
  }, [threadId, ready, goTo, ask, openSide, focusComposer]);

  // TLN-FR-GSLE: the message in the middle of the view.
  const { loadEarlier, loadLater } = conversation;
  useEffect(() => {
    const root = page.current;
    if (!root) return;
    const messages = () => root.querySelector<HTMLElement>(".comment-card__messages");
    let frame = 0;
    const read = () => {
      frame = 0;
      const list = messages();
      if (!list) return;
      const box = list.getBoundingClientRect();
      const foot = list.scrollHeight - list.scrollTop - list.clientHeight < 40;
      if (list.scrollTop < 400 && visibleFrom === 0) {
        const height = list.scrollHeight;
        void loadEarlier().then(() =>
          requestAnimationFrame(() => {
            // DSH-FR-QJEY: the place that the author reads does not move.
            if (list.scrollHeight > height && list.scrollTop < 400) list.scrollTop += list.scrollHeight - height;
          }),
        );
      }
      if (foot) {
        setReadAt(null);
        if (laterRef.current === 0) setAway(false);
        void loadLater();
        return;
      }
      const middle = box.top + box.height / 2;
      let id: string | null = null;
      for (const el of list.querySelectorAll<HTMLElement>("[data-comment-id]")) {
        if (el.getBoundingClientRect().top <= middle) id = el.dataset.commentId ?? id;
        else break;
      }
      setReadAt(comments.find((c) => c.id === id)?.createdAt ?? null);
    };
    const onScroll = (e?: Event) => {
      if (e && e.target !== messages()) return;
      if (frame === 0) frame = requestAnimationFrame(read);
    };
    // A jump to a message can leave the place of the scroll as it was.
    if (visibleFrom === 0) onScroll();
    // The list can appear after the last change of the page, so the page listens for it.
    root.addEventListener("scroll", onScroll, { passive: true, capture: true });
    return () => {
      cancelAnimationFrame(frame);
      root.removeEventListener("scroll", onScroll, { capture: true });
    };
  }, [comments, visibleFrom, loadEarlier, loadLater, rest]);

  // DSD-FR-NDVV: the edits, the new document, the plan proposal, or the work queue that the agent makes for a request of the author open in the side.
  /** The instant of the newest comment that the page saw. A jump in the conversation brings no new one. */
  const newestSeen = useRef<number | null>(null);
  /** The last message when the author closed the side. */
  const closedAfter = useRef<string | null>(null);
  const { side } = view;
  useEffect(() => {
    if (!last) return;
    const at = Date.parse(last.createdAt);
    const before = newestSeen.current;
    if (before !== null && at <= before) return;
    newestSeen.current = at;
    if (before === null || last.author.kind !== "agent") return;
    const edits = last.attachments.find((a) => a.kind === "promptProposal" && !a.update);
    const path = edits?.kind === "promptProposal" ? edits.path : createdDocuments(last)[0];
    const plan = last.attachments.find((a) => a.kind === "mapPlanProposal" && !a.update);
    // DRV-FR-ZFRP: the plan of the work of a drift check opens in the place of its page.
    // The agent can also put the work into a proposal that is there already.
    const work = last.attachments.find((a) => a.kind === "mapPlanProposal");
    if (work?.kind === "mapPlanProposal" && threadId && side?.kind === "drift" && waitsForPlan(side.checkId)) {
      endDriftPlan(side.checkId);
      openSide({ kind: "proposal", discussionId: threadId, proposalId: work.proposalId });
      return;
    }
    const asked = comments[comments.length - 2];
    const queued = last.attachments.some((a) => a.kind === "workQueue");
    if ((!path && !plan && !queued) || asked?.author.kind !== "human") return;
    // The author closed the side after this request, so it stays closed.
    if (closedAfter.current === asked.id) return;
    // Where the answer has both, the text of the document is a part of the plan.
    if (plan?.kind === "mapPlanProposal" && threadId) openSide({ kind: "proposal", discussionId: threadId, proposalId: plan.proposalId });
    else if (path) openSide({ kind: "document", path });
    else openSide({ kind: "queue" });
  }, [last, comments, openSide, threadId, side]);

  // ---- routes ----
  const targets = useMemo<FactoryRouteTargets>(
    () => ({ openFile: onOpenFile, openRun: onOpenRun, openRuns: onOpenRuns, showPlanItem: onShowDeliveryItem, ...factoryTabRoutes() }),
    [onOpenFile, onOpenRun, onOpenRuns, onShowDeliveryItem],
  );
  const inbox = data.inbox.state.data;
  const openCard = useCallback(
    (item: InboxItem) => {
      // INB-FR-HOTX: the panel is the place of the decision, and not a card.
      if (item.kind === "conflict") return showConflicts();
      // INB-FR-VRUM.
      if (item.kind === "drift" && item.proposalRef) {
        askDriftFocus(item.proposalRef.id);
        return openSide({ kind: "drift", checkId: item.proposalRef.id });
      }
      // INB-FR-LFYP: a proposal has its page, whatever discussion holds it.
      const scope = item.go?.scope;
      if (scope?.kind === "package") return openSide({ kind: "proposal", discussionId: scope.discussionId, proposalId: scope.proposalId, rowKey: scope.rowKey });
      const ref = item.proposalRef;
      if (hasNoCard(item) && ref?.discussionId) return openSide({ kind: "proposal", discussionId: ref.discussionId, proposalId: ref.id });
      setCurrent({ inboxId: item.id, title: item.title, at: clock().getTime() });
      if (item.kind === "hld_hunk") openSide({ kind: "document", path: item.title });
      // DPR-FR-SVAH.
      if (item.kind === "follow_up" && item.runId && item.proposalRef) openSide({ kind: "follow_up", runId: item.runId, followUpId: item.proposalRef.id });
      requestAnimationFrame(() => page.current?.querySelector("[data-testid=current-card]")?.scrollIntoView?.({ block: "nearest" }));
    },
    [openSide, clock],
  );
  const waitingFor = useCallback(
    (itemId: string) =>
      (inbox ?? []).find((i) => i.itemId === itemId || i.go?.approves.includes(itemId) || i.go?.starts.includes(itemId)) ?? null,
    [inbox],
  );
  const state = data.state.state.data;
  /** WQU-FR-KKBS, DSH-FR-KPEZ: the place of an item in the side. */
  const showItem = useCallback(
    (itemId: string) => {
      const item = state?.items.find((i) => i.itemId === itemId);
      const run = item?.latestRun?.runId ?? null;
      if (item?.kind === "feature") openSide({ kind: "feature", itemId });
      else if (item?.status === "merged" || item?.status === "awaiting_merge") openSide({ kind: "merge", itemId });
      else if (run) openSide({ kind: "run", runId: run, view: "run" });
      else openSide({ kind: "change_request", itemId });
    },
    [state, openSide],
  );
  const route = useCallback(
    (to: FactoryRoute) => {
      switch (to.kind) {
        case "run": {
          const item = (inbox ?? []).find((i) => i.runId === to.runId && (i.kind === "run_question" || i.kind === "failed_run"));
          if (item && to.view !== "run") return openCard(item);
          if (to.runId) return openSide({ kind: "run", runId: to.runId, view: to.view });
          break;
        }
        case "merge":
          if (to.itemId) return openSide({ kind: "merge", itemId: to.itemId });
          break;
        case "change_request":
          if (to.itemId) return openSide({ kind: "change_request", itemId: to.itemId });
          break;
        case "plan_feature":
          return openSide({ kind: "feature", itemId: to.itemId });
      }
      routeFactory(to, targets);
    },
    [inbox, openCard, openSide, targets],
  );
  const openMark = (mark: TaskMark) => {
    const waits = mark.itemId ? waitingFor(mark.itemId) : (inbox ?? []).find((i) => i.kind === "go" && i.go && i.go.withoutTask > 0);
    if ((mark.kind === "you" || mark.kind === "failed") && waits) openCard(waits);
    else if (mark.itemId) showItem(mark.itemId);
  };
  const openEntry = useCallback(
    (entry: DecisionEntry) => {
      const { kind, ref } = entry.subject;
      if (!ref) return;
      if (kind === "item") showItem(ref);
      else if (kind === "run") openSide({ kind: "run", runId: ref, view: "run" });
      else if (kind === "file") openSide({ kind: "document", path: ref });
      else if (kind === "milestone") openSide({ kind: "milestone", itemId: ref });
    },
    [showItem, openSide],
  );

  // ---- the component filter, and what waits ----
  const components = useMemo(() => featureComponents(data.index.state.data), [data.index.state.data]);
  const keepItem = useCallback((item: FactoryItem) => inComponent(item.linked, view.component, components), [view.component, components]);
  const keepInbox = useCallback((item: InboxItem) => inComponent(item.featureIds, view.component, components), [view.component, components]);

  // ---- the parts at rest ----
  const plan = data.plan.state.data;
  const reminders = data.reminders.state.data;
  const rows = useMemo(
    () => changeRows({ brief, inbox, plan, state, reminders, agent }),
    [brief, inbox, plan, state, reminders, agent],
  );
  const openRow = (row: ChangeRow) => {
    if (row.open?.kind === "card") {
      const { inboxId } = row.open;
      const item = inbox?.find((i) => i.id === inboxId);
      if (item) openCard(item);
    } else if (row.open?.kind === "item") showItem(row.open.itemId);
    else if (row.open?.kind === "note") onOpenNotes?.();
  };
  const questionSet = useQuestionSet(threadId ?? "");
  const askedTopic = questionSet ? (topicOfSet(openTopics, threadId, questionSet.topicId)?.id ?? null) : null;
  const decisionFor = (topic: Topic) => decisionOf(topic, inbox ?? [], askedTopic);
  const actOnTopic = (topic: Topic) => {
    if (topic.discussionId !== threadId) {
      onRevealDiscussion?.(topic.discussionId);
      return;
    }
    const decision = decisionFor(topic);
    if (decision === "questions") showQuestions(page.current);
    else if (decision) openCard(decision);
    else void goTo(topic.lastCommentId);
  };
  const topicTitle = (() => {
    const id = [...comments.slice(0, visibleFrom)].reverse().find((c) => c.topicId)?.topicId;
    if (!id) return null;
    return (
      timeline.state.data?.flatMap((d) => d.marks).find((m) => m.topicId === id)?.title ??
      openTopics.find((t) => t.id === id)?.title ??
      null
    );
  })();

  // ---- the side ----
  const conflicts = useConflicts();
  const conflictAgent = useConflictAgent();
  const taskNames = useTaskNames(unnamedRequests(state));
  const line = useMemo(
    () =>
      projectLine({
        milestones: data.milestones.state.data,
        plan,
        state,
        index: data.index.state.data,
        gaps: data.gaps.state.data,
        coverage: data.coverage.state.data,
        component: view.component,
        taskNames,
      }),
    [data.milestones.state.data, plan, state, data.index.state.data, data.gaps.state.data, data.coverage.state.data, view.component, taskNames],
  );
  const milestone = side?.kind === "milestone" ? ([...line.done, ...line.milestones].find((m) => m.id === side.itemId) ?? null) : null;
  // IMQ-FR-YUPT: the queue states the spend of the current milestone.
  const spendOf =
    side?.kind === "milestone" ? side.itemId : side?.kind === "queue" ? (line.milestones.find((m) => m.current)?.id ?? null) : null;
  const spend = useSpend(spendOf ? { kind: "milestone", itemId: spendOf } : null);
  const decidedAt = useMemo(() => ({ discussionId: threadId ?? "" }), [threadId]);
  // DCC-FR-JRZT: the decision on the page belongs to the card that the row opened.
  const followUpRow =
    side?.kind === "follow_up" ? (inbox ?? []).find((i) => i.kind === "follow_up" && i.runId === side.runId && i.proposalRef?.id === side.followUpId) : undefined;
  const followUpAt = { ...decidedAt, inboxId: followUpRow?.id ?? null };
  const nameOf = (id: string) => plan?.byId.get(id)?.name ?? state?.items.find((i) => i.itemId === id)?.name ?? null;
  const waiting = (inbox ?? []).filter(keepInbox).length;
  // DPR-FR-VDGK: the name of the work, and its counts.
  const { store: proposals, host: planHost } = useMapPlan();
  useSyncExternalStore(proposals.subscribe, proposals.getVersion);
  const sideProposal = side?.kind === "proposal" ? proposals.proposalOf(side.discussionId, side.proposalId) : null;
  const kindOf = planHost?.kindOfType ?? (() => null);
  const queueInput: WorkQueueInput = {
    state,
    plan,
    milestones: data.milestones.state.data,
    index: data.index.state.data,
    component: view.component,
  };
  const queue = side?.kind === "queue" ? workQueue(queueInput) : null;
  /** AFT-FR-PTAK: the count of the features and of the milestones. */
  const featuresFact = () => {
    const count = featureGroups(line).reduce((n, group) => n + group.rows.length, 0);
    const milestones = line.done.length + line.milestones.length;
    return `${count} in ${milestones} ${milestones === 1 ? "milestone" : "milestones"}`;
  };
  const queueFact = () => {
    if (!queue) return null;
    const cost = spend.state.data;
    const shown = cost && (cost.money !== null || cost.limit) ? ` · ${spendAmount(cost)}` : "";
    return `${queue.running.length} run · ${queue.next.length} next${shown}`;
  };
  const sideFact =
    side?.kind === "waits"
      ? String(waiting)
      : side?.kind === "queue"
        ? queueFact()
        : side?.kind === "features"
          ? featuresFact()
          : sideProposal
            ? countsOf(sideProposal, kindOf)
            : null;
  const sideName = !side
    ? ""
    : side.kind === "document"
      ? (side.path.split("/").pop() ?? side.path)
      : side.kind === "conflicts"
        ? headOf(conflicts.list)
      : side.kind === "drift"
        ? "Drift"
      : side.kind === "waits"
        ? "Waits for you"
        : side.kind === "queue"
          ? "Work queue"
        : side.kind === "features"
          ? "Features"
        : side.kind === "proposal"
          ? sideProposal
            ? workOf(proposals.viewOf(sideProposal), kindOf).name
            : "Plan proposal"
        : side.kind === "follow_up"
          ? "Follow-up"
        : side.kind === "run"
          ? (nameOf(state?.items.find((i) => i.runs.includes(side.runId))?.itemId ?? "") ?? "Run")
          : (milestone?.name ?? nameOf(side.itemId) ?? "Not in the plan any more");
  const documents = useMemo(() => (side?.kind === "document" ? documentsWith(comments, side.path) : []), [side, comments]);
  // DSD-FR-BRPV.
  const lastName = useRef("");
  const fileGone = useFileGone(side?.kind === "document" ? side.path : null);
  const driftGone = useDriftGone(side?.kind === "drift" ? side.checkId : null);
  const isGone =
    fileGone ||
    driftGone ||
    (data.milestones.state.data !== null &&
      goneFromPlan(side, plan, state, (id) => [...line.done, ...line.milestones].some((m) => m.id === id)));
  if (side && !isGone) lastName.current = sideName;
  const { closeSide } = view;
  useEffect(() => {
    if (!isGone) return;
    logInfo(["frontend"], "the thing in the side is gone", { file: fileGone });
    setGone(`${driftGone ? "This drift check" : lastName.current || "This thing"} ${fileGone || driftGone ? "is no longer in the project" : "is no longer in the plan"}.`);
    closeSide();
  }, [isGone, fileGone, driftGone, closeSide]);
  useEffect(() => {
    // A thing that is gone closes the side in the same step, and its sentence stays.
    if (side && !isGone) setGone(null);
  }, [side, isGone]);
  const openTab = () => {
    if (!side) return;
    if (side.kind === "document") {
      requestProjectView(side.path);
      onOpenFile(side.path);
      return;
    }
    const tab = tabOf(side);
    if (tab) openFactoryTab(tab);
  };

  /** AFT-FR-CUPL: a row of all features opens its place. **Back** returns to the list. */
  const openFeature = ({ feature, milestoneId }: FeatureRow) => {
    if (feature.kind === "feature") return openSide({ kind: "feature", itemId: feature.id });
    if (milestoneId) return openSide({ kind: "milestone", itemId: milestoneId });
    const file = data.index.state.data?.files.find((f) => f.parts.some((part) => part.key === feature.id))?.path;
    if (!file) return;
    recordHldRequest(file, { gapFilter: true });
    openSide({ kind: "document", path: file });
  };

  // ---- the page ----
  const hasHld = (data.index.state.data?.files ?? []).some((f) => !f.missing);
  const empty = conversation.thread !== null && comments.length === 0;
  const hidden = comments.slice(0, visibleFrom);
  const cutLine =
    visibleFrom > 0 ? (
      <CutLine day={dayWords(hidden[hidden.length - 1].createdAt, now)} topic={topicTitle} onOpen={showEarlier} />
    ) : null;
  // DSH-FR-JIEE: the changes stand also under the new messages of a pause.
  const changes = !empty && brief && (
    <Changes since={brief.since} rows={rows} now={now} onOpen={openRow} onUpdatePlan={() => ask(planUpdateRequest(brief))} />
  );
  const restParts = rest ? (
    <div className="dash-rest" data-testid="rest">
      <h2 className="dash-rest__title">{headingOf(now)}</h2>
      {empty && data.index.state.data !== null && (
        <FirstText
          agent={agent}
          hasHld={hasHld}
          onReadDocuments={() => ask("Read the documents of this project, and tell me what it is. Then help me to write its high-level design.")}
          onStartFromDocument={() => page.current?.querySelector<HTMLInputElement>(".comment-attach input[type=file]")?.click()}
        />
      )}
      {changes}
    </div>
  ) : fresh && visibleFrom > 0 && !answering ? (
    changes
  ) : null;

  return (
    <div
      className="dash-page"
      data-testid="dashboard"
      ref={page}
      onClickCapture={(e) => {
        clicked.current = (e.target as Element).closest<HTMLElement>("button");
      }}
    >
      <div className="dash-main">
        <ProjectLine
          data={data}
          view={view}
          full={rest && side === null}
          agent={agent}
          waiting={waiting}
          limitAsked={limitAsked}
          onClear={
            rest || !last || answering
              ? undefined
              : () => {
                  logInfo(["frontend"], "dashboard conversation cut", { cause: "author" });
                  setCurrent(null);
                  setAway(false);
                  setNow(clock());
                  setCut(cutValue({ at: new Date(Math.max(Date.parse(last.createdAt), clock().getTime())).toISOString() }));
                }
          }
          onOpenMap={() => onShowDeliveryItem(null)}
          onReconcile={() => openFactoryTab({ kind: "reconcile" })}
          onDrift={() => quote("Check for drift: ")}
          onSettings={onOpenSettings}
        />
        <div className="dash-talk" data-rest={rest || undefined}>
          <Timeline
            days={timeline.state.data ?? []}
            today={localDate(now)}
            readAt={readAt}
            readTopic={readTopic}
            search={search}
            onMark={(mark) => {
              if (mark.commentId) return void goTo(mark.commentId);
              if (mark.discussionId) return onRevealDiscussion?.(mark.discussionId);
              if (!mark.entryId) return;
              const known = conversation.entries.find((e) => e.id === mark.entryId);
              if (known) return openEntry(known);
              // The conversation holds the entries of its own part alone.
              // An open topic can have a later instant than its newest decision.
              const at = mark.decisions?.[mark.decisions.length - 1]?.at ?? mark.at;
              void api.listDecisions(at, at).then(
                (list) => {
                  const entry = list.find((e) => e.id === mark.entryId);
                  if (entry) openEntry(entry);
                },
                (e: unknown) => logWarn(["frontend"], "a decision could not be read", { code: factoryErrorCode(e) }),
              );
            }}
            onDay={(day) => {
              if (day.firstCommentId) void goTo(day.firstCommentId);
            }}
          />
          {conversation.error && !thread ? (
            <div className="dash-failed" role="alert">
              <p>The conversation could not be opened.</p>
              <button type="button" className="btn btn--default btn--sm" onClick={conversation.retry}>
                Try again
              </button>
            </div>
          ) : (
            <ConversationView
              conversation={conversation}
              host={host}
              owner="dashboard"
              placeholder={
                side?.kind === "drift" ? "Ask, or say what you want instead" : rest ? "What do you want to work on?" : answering ? `You can write now. ${agent} reads it before the next step.` : `Message ${agent}`
              }
              fresh={fresh}
              withDreams
              visibleFrom={visibleFrom}
              head={cutLine}
              tail={
                <>
                  {thread && <Unanswered key={thread.id} thread={thread} agent={agent} whole={conversation.later === 0} />}
                  {restParts}
                  {gone && (
                    <p className="dash-event" role="status">
                      {gone}
                    </p>
                  )}
                  {away && (
                    <button type="button" className="btn btn--default btn--sm dash-today" onClick={backToToday}>
                      Back to today
                    </button>
                  )}
                </>
              }
              below={
                rest ? (
                  <StillOpen
                    topics={openTopics}
                    now={now}
                    actionOf={(topic) => (decisionFor(topic) ? "Decide" : "Continue")}
                    onAct={actOnTopic}
                    onDrop={dropTopic}
                  />
                ) : null
              }
              current={current}
              onCloseCurrent={() => setCurrent(null)}
              topics={openTopics}
              onDropTopic={dropTopic}
              now={now}
              onOpenEntry={openEntry}
              onPosted={() => {
                markSeen();
                setSent((n) => n + 1);
              }}
            />
          )}
        </div>
      </div>
      {side && (
        <Side
          thing={side}
          name={sideName}
          fact={milestone ? milestoneFact(milestone, spend.state.data) : sideFact}
          share={view.sideShare}
          onShare={view.setSideShare}
          canGoBack={view.back.length > 0}
          onBack={view.goBack}
          clicked={clicked}
          onOpenTab={side.kind === "document" || tabOf(side) ? openTab : undefined}
          onClose={(stop) => {
            closedAfter.current = last?.id ?? null;
            logDebug(["frontend"], "dashboard side closed", { kind: side.kind });
            view.closeSide();
            // DSH-FR-JCWB: the control that opened the side can be gone, such as **Read it all**.
            requestAnimationFrame(() => {
              focusStopOr(page.current, stop, focusComposer);
            });
          }}
          agent={agent}
          onAsk={(text) => askAbout({ label: sideName, selection: selectionOf(side), quote: { text, from: sideName } })}
          pager={
            side.kind === "document" && documents.length > 0 ? (
              <DocumentPager
                key={documents.map((d) => d.proposalId).join()}
                documents={documents}
                path={side.path}
                onShow={(path) => openSide({ kind: "document", path })}
              />
            ) : null
          }
        >
          {side.kind === "document" && (
            <DocumentView
              path={side.path}
              hunkId={side.hunkId}
              sessions={sessions}
              agent={agent}
              decidedAt={decidedAt}
              onSubject={focusComposer}
            />
          )}
          {side.kind === "proposal" && (
            <ProposalPage
              key={side.proposalId}
              discussionId={side.discussionId}
              proposalId={side.proposalId}
              at={side}
              factory={state}
              plan={plan}
              agent={agent}
              onDecided={host.onChanged}
              onSay={(text) => sayIn(text, side.discussionId)}
              onDiscuss={side.discussionId === threadId ? discussPart : null}
              onOpen={(item) => showItem(item.itemId)}
            />
          )}
          {side.kind === "follow_up" && (
            <FollowUpPage
              key={`${side.runId} ${side.followUpId}`}
              runId={side.runId}
              followUpId={side.followUpId}
              factory={state}
              plan={plan}
              at={followUpAt}
              onDecided={host.onChanged}
              onDiscuss={(name) => askAbout({ label: name, quote: { text: "", from: `About ${name}, the follow-up ${side.followUpId} of the run ${side.runId}` } })}
              onOpen={(item) => showItem(item.itemId)}
              onOpenRun={() => openSide({ kind: "run", runId: side.runId, view: "run" })}
            />
          )}
          {side.kind === "conflicts" && (
            <ConflictPanel
              agent={conflictAgent}
              isReading={answering}
              openerOf={conflictOpener}
              onDiscuss={focusComposer}
              onClose={view.closeSide}
            />
          )}
          {side.kind === "drift" && (
            <DriftPage
              key={side.checkId}
              checkId={side.checkId}
              agent={agent}
              sent={sent}
              onShowFile={(path) => openSide({ kind: "document", path })}
              onShowCheck={(checkId) => openSide({ kind: "drift", checkId })}
            />
          )}
          {side.kind === "waits" && (
            <WaitsList inbox={data.inbox.state} plan={plan} keep={keepInbox} component={view.component} onOpen={openCard} at={decidedAt} onChanged={host.onChanged} now={now} />
          )}
          {queue && (
            <ImplementationQueue
              queue={queue}
              input={queueInput}
              now={now}
              paused={Boolean(state?.paused)}
              error={data.state.state.error}
              onRetry={data.refreshAll}
              onState={(next) => data.state.refresh(() => Promise.resolve(next))}
              onOpen={showItem}
              onOpenWaits={() => openSide({ kind: "waits" })}
            />
          )}
          {side.kind === "features" && <AllFeatures model={line} onOpen={openFeature} />}
          {side.kind === "milestone" &&
            (milestone ? (
              <MilestoneView
                milestone={milestone}
                view={view.queueView}
                onView={view.setQueueView}
                state={data.state.state}
                plan={data.plan.state}
                spend={spend.state}
                keep={keepItem}
                showDelivered={view.showDelivered}
                onShowDelivered={view.setShowDelivered}
                onState={(next) => data.state.refresh(() => Promise.resolve(next))}
                onReload={data.refreshAll}
                onRoute={route}
                onOpen={openMark}
                agent={agent}
                onAsk={(mark) =>
                  askAbout({ label: mark.name, selection: mark.itemId ? { itemId: mark.itemId } : { draftId: mark.id } })
                }
                onOpenMap={() => onShowDeliveryItem(milestone.id)}
              />
            ) : (
              <p className="dash-side__note">This milestone is no longer in the plan.</p>
            ))}
        </Side>
      )}
    </div>
  );
}
