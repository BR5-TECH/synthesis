import { useEffect } from "react";
import type { OpenableArtifact, Tab } from "../types";
import { TerminalTab } from "./Terminals/TerminalTab";
import { TaskPreviewView } from "./TaskPreview";
import type { EditSessionStore } from "../state/editSessions";
import type { TaskSessionStore } from "../state/taskSessions";
import type { FlowSessionStore } from "../state/flowSessions";
import type { NamedTaskOutcome } from "../hooks/shell/taskActions";
import type { GithubPollingController } from "../hooks/useGithubPolling";
import { Dashboard } from "./Dashboard";
import { FlowCanvas, fileBinding } from "./Flow";
import { EditorTab } from "./Editor/EditorTab";
import { DiffView } from "./DiffView";
import { VersionView, type RestoreVersion } from "./History/VersionView";
import { SearchResults } from "./SearchResults";
import { NewArtifactWorkspace } from "./NewArtifactWorkspace";
import { ConversationTabView } from "./ConversationTabView";
import type { SearchSessionStore } from "../state/searchSessions";
import type { SpecMapSessionStore } from "../state/specMap/session";
import { SpecMap } from "./SpecMap";
import { DocumentTextViewer } from "./DocumentViewer";
import { PdfViewer } from "./PdfViewer";
import { OpenSpecChangeWorkspace } from "./OpenSpecChange";
import { FactoryTabView } from "./Factory/tabs/FactoryTabView";
import { InPlaceReviewScope } from "./MapPlanProposal";
import { LinkOpenerContext, setWindowLinkOpener } from "./linkFollow";
import { useViewportLinkOpener } from "../hooks/shell/useFileLinkOpener";
import type { Discussion, SearchHit } from "../types";

interface ViewportProps {
  activeTab: string;
  activeT: Tab | undefined;
  onOpenArtifact: (item: OpenableArtifact) => void;
  onOpenRuns: () => void;
  /** HVW-FR-06: restore the version that a History detail tab shows. */
  onRestoreVersion?: RestoreVersion;
  /** EDT-FR-28: the shell-owned store the Editor's state outlives this mount in. */
  sessions: EditSessionStore;
  /** FLO-FR-30: the shell-owned store a Flow's graph and dirty state live in. */
  flows: FlowSessionStore;
  /** NAW-FR-09 / NAW-FR-11: the store a task's selection and buffer outlive this mount in. */
  tasks: TaskSessionStore;
  /** SCH-FR-09: follow a result from the Search results tab to its surface. */
  onActivateSearchHit: (hit: SearchHit) => void;
  /** SCH-FR-11: the shell-owned store a tab's finished result set survives in. */
  searches: SearchSessionStore;
  /**
   * CMT-FR-36 / CMP-FR-11: the thread an Editor tab should land on, set by the
   * Comments panel's click-through. Applies only to the tab whose artifact it
   * names, so switching to another tab does not carry the focus along.
   */
  focusThread?: { artifactId: string; threadId: string } | null;
  onThreadFocused?: () => void;
  /** CVP-FR-60: a note's opening post created its discussion; the tab binds to it. */
  onConversationOpened?: (tabId: string, discussion: Discussion) => void;
  /** NAW-FR-04 / NAW-FR-24: the strip follows a task's rename and its departure. */
  onTaskChanged: () => void;
  /**
   * DRS-FR-22 / NAW-FR-25: bumped whenever a task's record or file set moves,
   * from this tab or from anywhere else. A New Artifact tab needs it because a
   * rename made in the Tasks panel renames the task's **primary file** too,
   * and a tab that heard only about the name would go on showing — and writing
   * to — the file's old path.
   */
  tasksRevision: number;
  /**
   * NAW-FR-20 / GRU-FR-MYFA: a graduation was enqueued. The task is not ended by
   * it — the run is, so the shell routes to the run rather than closing the tab.
   */
  onGraduationStarted: (runId: string) => void;
  /**
   *: the graduation start preflight's optional push needs a GitHub
   * token chosen, which is the shell's picker rather than a tab's.
   */
  /**
   * NAW-FR-BJQX: open the run that the tab of a locked task names.
   */
  onOpenRun: (runId: string) => void;
  /** NAW-FR-03: open an existing task in a New Artifact tab, by its id. */
  onOpenTask: (taskId: string) => void;
  /**
   * MDL-FR-JIKK: open the Map tab on its Delivery lens, with one milestone
   * selected, or with none for null (per MDL-FR-JIKK).
   */
  onShowDeliveryItem?: (itemId: string | null) => void;
  /**
   * FLO-FR-NRBV: create a task named after a plan item, with no tab opened.
   */
  onCreateTaskForFlow?: (name: string) => Promise<NamedTaskOutcome>;
  /** FLO-FR-NRBV: open the task that a plan item just created. */
  onOpenTaskTab?: (task: { id: string; name: string }) => void;
  /**
   * NAW-FR-28: **Archive** closes the tab, because a task being retired is one
   * the author is finished looking at. The shell's ordinary tab close, not the
   * graduation path — the task still exists, and its retained selection and
   * buffers stay with it (NAW-FR-16, NAW-FR-23).
   */
  onCloseTab: (tabId: string) => void;
  onTaskRenamed: (taskId: string, name: string) => void;
  /** SMP-FR-QNUH: the shell-owned map session the Map tab renders from. */
  specMap: SpecMapSessionStore;
  /** SNV-FR-56: a dialog of the Map tab closes every other floating overlay. */
  onOverlayOpening?: () => void;
  /**
   * MDL-FR-QEXS / MDL-FR-UKGH / MDL-FR-JRGK: the polling view and the claim
   * flow the Delivery lens offers on a task.
   */
  githubPolling?: GithubPollingController | null;
  /** MDL-FR-XMQU / MDL-FR-WAOZ: open a section of Project settings. */
  onOpenProjectSettings?: (section: "delivery" | "factory" | "github-polling" | "project") => void;
  /** DSH-FR-YEAM: show the Notes panel. */
  onOpenNotes?: () => void;
  /** DSH-FR-YTLV: show a discussion in its own place, by its id. */
  onRevealDiscussion?: (discussionId: string) => void;
  /** MDL-FR-DHHW / LIB-FR-18: reveal a file in the Project panel. */
  onRevealInProject?: (artifactId: string) => void;
  /** EDT-FR-GEHE: open a file as a click in the Project panel opens it. */
  onActivateFile?: (item: OpenableArtifact) => void;
  /** EDT-FR-AWFH: the absolute paths of the project root. */
  projectRoots?: readonly string[];
  /** SMP-FR-JVCU: the key of the open project's layout record. */
  projectKey?: string;
}

const NO_ROOTS: readonly string[] = [];

/**
 * Routes the focused tab to its surface: the Dashboard by tab id, then a Flow
 * tab vs an Editor tab by `kind` (LIB-FR-03). Neither settings surface appears
 * here — each is a native child window rather than a tab of this viewport
 * (per `SWN-settings-windows.md` SWN-FR-01, `TAB-tabs.md` TAB-FR-03).
 * The Editor is keyed by the artifact (falling back to the tab id) so switching
 * artifacts gives a fresh Editor + Tiptap instance. That remount costs the
 * artifact nothing: its buffer, dirty flag, mode and undo history live in the
 * shell's session store, which the Editor resumes from (EDT-FR-29/EDT-FR-30).
 */
export function Viewport(props: ViewportProps) {
  const { activeTab, activeT } = props;
  // EDT-FR-GEHE / EDT-FR-QBIE / EDT-FR-YXUD: the rich surfaces of each tab
  // follow a file link through the shell.
  const linkOpener = useViewportLinkOpener(
    props.projectRoots ?? NO_ROOTS,
    props.onActivateFile ?? props.onOpenArtifact,
    activeT?.artifactId ?? null,
    activeTab,
  );
  // SDV-FR-SCQM: the document view stands outside the viewport.
  useEffect(() => {
    setWindowLinkOpener(linkOpener);
    return () => setWindowLinkOpener(null);
  }, [linkOpener]);
  const surface = (
    <LinkOpenerContext.Provider value={linkOpener}>
      <ViewportSurface {...props} />
    </LinkOpenerContext.Provider>
  );
  // MPV-FR-HGLN: each tab that shows a discussion holds its own review of plan
  // proposals. The Map tab holds the review of its map session.
  if (!activeTab || activeT?.kind === "map") return surface;
  return (
    // DPR-FR-VDGK: the Dashboard shows a proposal as a page in its side.
    <InPlaceReviewScope key={activeT?.id ?? activeTab} openTask={props.onOpenTask} sheet={activeTab !== "dashboard"}>
      {surface}
    </InPlaceReviewScope>
  );
}

function ViewportSurface({
  activeTab,
  activeT,
  onOpenArtifact,
  onOpenRuns,
  onRestoreVersion,
  sessions,
  flows,
  tasks,
  onActivateSearchHit,
  searches,
  focusThread,
  onThreadFocused,
  onConversationOpened,
  onTaskChanged,
  tasksRevision,
  onGraduationStarted,
  onOpenRun,
  onShowDeliveryItem,
  onCreateTaskForFlow,
  onOpenTask,
  onOpenTaskTab,
  onCloseTab,
  onTaskRenamed,
  specMap,
  onOverlayOpening,
  githubPolling,
  onOpenProjectSettings,
  onOpenNotes,
  onRevealDiscussion,
  onRevealInProject,
  projectKey,
}: ViewportProps) {
  // TAB-FR-01: the viewport holds tab content and nothing else. The strip never
  // empties while a project is open (TAB-FR-15), so in practice there is always
  // an active tab; this is a defensive floor, not a state the shell reaches —
  // without it an unrecognised id would fall through to the Editor branch below
  // and render one on nothing.
  if (!activeTab) return null;
  if (activeTab === "dashboard")
    return (
      <Dashboard
        sessions={sessions}
        onOpenFile={(path) => onOpenArtifact({ id: path, name: path.split("/").pop() ?? path })}
        onOpenRun={onOpenRun}
        onOpenRuns={onOpenRuns}
        // PRL-FR-OGVE / WQU-FR-PBWO: the Map tab on its Delivery lens.
        onShowDeliveryItem={(itemId) => onShowDeliveryItem?.(itemId)}
        onOpenNotes={onOpenNotes}
        onRevealDiscussion={onRevealDiscussion}
        onOpenSettings={onOpenProjectSettings && (() => onOpenProjectSettings("factory"))}
        // DSH-FR-LQRT / DSD-FR-ZBAK: the view is restored per project.
        projectKey={projectKey}
      />
    );
  // TAB-FR-QXMV / TAB-FR-23: a conversation tab, keyed on the tab's own id so a
  // note's opening tab turns into its discussion's tab without a remount. It
  // outlives every file the conversation was about (TAB-FR-24).
  if (activeT?.kind === "conversation")
    return (
      <ConversationTabView
        key={activeT.id}
        tab={activeT}
        onOpened={(tabId, discussion) =>
          onConversationOpened?.(tabId, discussion)
        }
      />
    );
  // CHG-FR-18: a Diff tab renders one file's diff for one comparison. Keyed on
  // the tab id, which already encodes that pair (CHG-FR-19).
  if (activeT?.kind === "diff" && activeT.diff)
    return (
      <DiffView key={activeT.id} target={activeT.diff} sessions={sessions} />
    );
  // HVW-FR-02: one version of an artifact, keyed on the version it shows.
  if (activeT?.kind === "history" && activeT.history && onRestoreVersion)
    return (
      <VersionView
        key={activeT.id}
        target={activeT.history}
        sessions={sessions}
        flows={flows}
        onRestore={onRestoreVersion}
        onOpenArtifact={onOpenArtifact}
        onOpenTaskById={onOpenTask}
        onOverlayOpening={onOverlayOpening}
      />
    );
  // SCH-FR-08 / SCH-FR-11: the full results page. Keyed on the tab id (which
  // already encodes the query and mode), so returning to it shows the same
  // result set rather than re-dispatching (SCH-FR-11).
  if (activeT?.kind === "search" && activeT.search)
    return (
      <SearchResults
        key={activeT.id}
        tabId={activeT.id}
        target={activeT.search}
        onActivate={onActivateSearchHit}
        sessions={searches}
      />
    );
  // NAW-FR-01: a task opens in a New Artifact tab, keyed on the task's own id
  // so switching tasks gives the workspace a fresh mount (TAB-FR-17).
  if (activeT?.kind === "draft" && activeT.draftId)
    return (
      <NewArtifactWorkspace
        key={activeT.draftId}
        taskId={activeT.draftId}
        tasks={tasks}
        // NAW-FR-04 / DRP-FR-11: the tab's label is the shell's copy of the
        // task name, kept current by every rename wherever it was made, so the
        // chrome inside the tab reads the same name the strip does.
        name={activeT.label}
        onTaskChanged={onTaskChanged}
        tasksRevision={tasksRevision}
        onGraduationStarted={onGraduationStarted}
        onOpenRun={onOpenRun}
        onArchived={() => onCloseTab(activeT.id)}
        onNameChanged={(name) => onTaskRenamed(activeT.draftId!, name)}
        onOpenArtifact={onOpenArtifact}
        // NAW-FR-PHGO: a plan tag of a delivery item shows it on the Map tab.
        onShowDeliveryItem={onShowDeliveryItem}
      />
    );
  // SMP-FR-KQTD: the one Map tab renders from the shell's map session, which
  // outlives this mount (SMP-FR-QNUH).
  if (activeT?.kind === "map")
    return (
      <SpecMap
        store={specMap}
        // SMP-FR-JVCU: a new map session starts from the project's saved view.
        projectKey={projectKey}
        // SMI-FR-GAJD: Open in editor takes the shell's ordinary open route.
        onOpenArtifact={onOpenArtifact}
        onOverlayOpening={onOverlayOpening}
        // MDL-FR-VLQJ: the Map tab takes the role of the delivery's Flow tab.
        delivery={{
          flows,
          claims: githubPolling,
          onOpenProjectSettings,
          onRevealInProject,
          // NAW-FR-03 / FLO-FR-NRBV: the task of a plan item opens in a New Artifact tab.
          onCreateTask: onCreateTaskForFlow,
          onOpenTask: onOpenTaskTab,
          onOpenTaskById: onOpenTask,
        }}
      />
    );
  // TAB-FR-LKCT / TAB-FR-QXRF: the viewer-only tabs of the Documents
  // collection, each keyed on the document id so a second document gives the
  // viewer a fresh mount. Neither is an Editor and neither holds a session.
  if (activeT?.kind === "document" && activeT.documentId)
    return <DocumentTextViewer key={activeT.id} documentId={activeT.documentId} />;
  // TAB-FR-CIGU / DCR-FR-HWLA: the read-only preview of a new-task proposal.
  if (activeT?.kind === "taskPreview" && activeT.proposalId)
    return (
      <TaskPreviewView key={activeT.id} proposalId={activeT.proposalId} label={activeT.label} />
    );
  // OCW-FR-DMGL / TAB-FR-KOTW: the change workspace, keyed on the tab id, which
  // names the location and the change.
  if (activeT?.kind === "openspecChange" && activeT.openspecChange)
    return (
      <OpenSpecChangeWorkspace
        key={activeT.id}
        tabId={activeT.id}
        target={activeT.openspecChange}
        onOpenArtifact={onOpenArtifact}
      />
    );
  // TAB-FR-RHHY: a Factory tab, keyed on the tab id, which names its subject.
  if (activeT?.kind === "factory" && activeT.factory)
    return <FactoryTabView key={activeT.id} target={activeT.factory} />;
  // TAB-FR-VKPS / TRM-FR-XBVB: one terminal session, keyed on its id.
  if (activeT?.kind === "terminal" && activeT.terminalId)
    return <TerminalTab key={activeT.id} terminalId={activeT.terminalId} />;
  if (activeT?.kind === "pdf" && activeT.documentId)
    return <PdfViewer key={activeT.id} documentId={activeT.documentId} />;
  if (activeT?.kind === "flow")
    return (
      <FlowCanvas
        key={activeT.artifactId ?? activeTab}
        binding={fileBinding(flows, activeT.artifactId)}
        // FLO-FR-12: an item's artifact click-through opens that artifact in
        // its natural surface, through the same shell entry point every other
        // surface routes an open through (LIB-FR-03 / TAB-FR-07).
        onOpenArtifact={onOpenArtifact}
        // FLO-FR-NRBV / FLO-FR-QZUR: the task of a plan item is created, and
        // opened in a New Artifact tab, by the shell's own task routes.
        onCreateTask={onCreateTaskForFlow}
        onOpenTask={onOpenTaskTab}
        onOpenTaskById={onOpenTask}
      />
    );
  return (
    <EditorTab
      key={activeT?.artifactId ?? activeTab}
      artifactId={activeT?.artifactId}
      artifactName={activeT?.label}
      artifactType={activeT?.type}
      sessions={sessions}
      focusThreadId={
        focusThread && focusThread.artifactId === activeT?.artifactId
          ? focusThread.threadId
          : null
      }
      onThreadFocused={onThreadFocused}
      // EDT-FR-LGQA: an Editor tab carries the table of contents control.
      toc
      // PGV-FR-RMHU: and the page view.
      pages
    />
  );
}
