import { TerminalsPanel, type TerminalsPanelProps } from "./Terminals/TerminalsPanel";
import { projectIsOnWindows } from "../state/environmentAddress";
import * as api from "../api";
import { useGoneActiveRoot } from "../state/activeRootHealth";
import { Icon } from "./icons";
import { AppIcon } from "./AppIcon";
import { TopChromeSearch } from "./TopChromeSearch";
import { useMirroredClusterWidth } from "../hooks/useMirroredClusterWidth";
import { useTasksPanelState } from "../hooks/useTasksPanelState";
import { useLibraryPanelState } from "../hooks/useLibraryPanelState";
import { useNotesPanelState } from "../hooks/useNotesPanelState";
import { useCommentsPanelState } from "../hooks/useCommentsPanelState";
import { AgentsChromeControl } from "./Agents";
import { SynthesisStatusControl } from "./SynthesisStatusControl";
import { ProjectSwitcher } from "./ProjectSwitcher";
import { WorktreeSelector, type SwitchOutcome } from "./WorktreeSelector";
import { WorkStreamSelector } from "./WorkStreamSelector";
import type { PullRequestSource } from "./CreatePullRequest/types";
import type { PullOutcome } from "../types";
import { PushControl } from "./PushControl";
import { UpdateFromMainControl } from "./UpdateFromMainControl";
import { Library } from "./Library";
import { DocumentsPanel } from "./Documents";
import { HldPanel, type HldPanelProps } from "./HldPanel";
import { Notes } from "./Notes";
import { Comments } from "./Comments";
import type { DiscussionReveal } from "../state/revealDiscussion";
import { Changes } from "./Changes";
import { TasksPanel } from "./TasksPanel";
import { Tooltip } from "./Tooltip";
import { isToggleActive } from "../state/panelToggle";
import type { CommitFile } from "./CommitMessageModal";
import type { TabAttention } from "./TabStrip";
import type { RollbackFile } from "./RollbackConfirm";
import { ThemeSelector } from "./ThemeSelector";
import type {
  AgentScope,
  BottomSurface,
  CommitOutcome,
  DocumentEntry,
  RollbackResult,
  DiffTarget,
  NotesEntity,
  OpenableArtifact,
  PanelRevealRequest,
  PanelSurface,
  ProjectHandle,
  SearchHit,
  SearchMode,
  ThemePreference,
  TreeNode,
  WorktreeContext,
  WorktreeEntry,
} from "../types";

interface TopChromeProps {
  projectName: string;
  // Path of the open project, so the switcher can flag the current entry
  // (SNV-FR-20).
  projectPath: string;
  // SNV-FR-19 / SNV-FR-22: switch the active project, or leave for the picker.
  onSwitchProject: (handle: ProjectHandle) => void;
  // OVW-FR-11 / EDT-FR-33: gate a switch on writing the outgoing project's
  // pending Editor changes; false cancels it. Required — see ProjectSwitcher.
  onBeforeSwitchProject: () => Promise<boolean>;
  onOpenAnother: () => void;
  onMoveProject?: () => void;
  // PJT-FR-GASB: the switcher resolves a pick and leaves the choice of tab to the
  // host. Absent, it opens the pick in this window as before.
  resolveProjects?: boolean;
  // PJT-FR-VRRI: the project tab strip, between the search bar and the trailing
  // cluster. Absent on macOS and while one project is open.
  projectTabs?: React.ReactNode;
  // SNV-FR-32 / WTS-FR-02: the worktree rooting the project, or null when the
  // project's content root is not inside a Git repository — in which case no
  // selector is rendered and the project switcher is followed directly by the
  // search bar.
  activeWorktree: WorktreeEntry | null;
  // OVW-FR-12: run a switching operation through the worktree-switch
  // transition. Owned by the shell so the selector and the Git panel share one
  // implementation of it.
  onSwitchWorktree: (
    operation: () => Promise<WorktreeContext>,
  ) => Promise<SwitchOutcome>;
  // WSS-FR-KHGP: open the Create a PR window for a work stream.
  onCreatePullRequest?: (source: PullRequestSource) => void;
  // WSS-FR-QSAF: an update refused for uncommitted work routes to the Changes
  // panel, which is where that work is settled.
  onOpenChanges: () => void;
  // WSS-FR-AWRS: open a stream's merge run in the Runs panel, the result a
  // `run` address has (NTF-FR-17).
  onOpenRun: (runId: string) => void;
  // The shared user-global theme *preference* (SNV-FR-15). The selector mirrors
  // the Global settings Appearance section and edits the same value.
  themePref: ThemePreference;
  onSelectTheme: (pref: ThemePreference) => void;
  searchOpen: boolean;
  setSearchOpen: (open: boolean) => void;
  // NAW-FR-01: opening the project switcher's dropdown closes every other
  // floating overlay of the main window, the status bar's in-flight operations
  // overlay included (STB-FR-12).
  onOverlayOpening: () => void;
  // SCH-FR-08: open a Search results tab over this query and mode, dispatching
  // its own `scope = full` search.
  onOpenSearchResults: (query: string, mode: SearchMode) => void;
  // SCH-FR-09: follow an overlay result to its surface.
  onActivateSearchHit: (hit: SearchHit) => void;
  // WTS-FR-35 / GHA-FR-16: the refresh control's remote leg was blocked on token
  // selection. Resolves with whether one was chosen, so the refresh can re-run or
  // abandon its remote half.
  onRequestGithubToken: () => Promise<boolean>;
  // WTS-FR-35 / GHA-FR-19: where the note sends the author when no token is
  // stored at all and there is nothing to pick between.
  onOpenGlobalSettings: () => void;
  // WTS-FR-DVGQ: a pull found the branch diverged; the shell opens the dialog.
  onPullDiverged?: (outcome: PullOutcome) => void;
  // UFM-FR-VOAM / WTS-FR-HHRF: open the update from main window for a worktree.
  onOpenUpdateFromMain?: (worktreePath: string) => void;
  // AGT-FR-06 / AGT-FR-07: a roster row, and its add action, open the Settings
  // window on the Project Agents or the Personal Agents section of the agent's
  // scope, with an editor open — that agent's, or a fresh one for `null`.
  onOpenAgentInSettings: (agentId: string | null, scope: AgentScope) => void;
  // AGT-FR-08: where the roster's empty state names agents as being described.
  onOpenProjectSettings: () => void;
  // SNV-FR-59 / GPR-FR-PJDT: the control of the default agent. The shell gives
  // it, because it follows the active tab.
  agentPresence?: (onOverlayOpening: () => void) => React.ReactNode;
  // SNV-FR-56: the roster's open state, owned by the shell like `searchOpen`.
  agentsRosterOpen: boolean;
  setAgentsRosterOpen: (open: boolean) => void;
  // SNV-FR-QXTH / SNV-FR-56: the theme selector's dropdown, held by the shell.
  themeMenuOpen: boolean;
  setThemeMenuOpen: (open: boolean) => void;
  // SSC-FR-KDZY / SNV-FR-56: the synthesis status panel's open state, held by
  // the shell. Absent, the control holds it itself.
  synthesisStatusOpen?: boolean;
  setSynthesisStatusOpen?: (open: boolean) => void;
}

export function TopChrome({
  projectName,
  projectPath,
  onSwitchProject,
  onBeforeSwitchProject,
  onOpenAnother,
  onMoveProject,
  resolveProjects,
  projectTabs,
  activeWorktree,
  onSwitchWorktree,
  onCreatePullRequest,
  onOpenChanges,
  onOpenRun,
  themePref,
  onSelectTheme,
  searchOpen,
  setSearchOpen,
  onOverlayOpening,
  onOpenSearchResults,
  onActivateSearchHit,
  onRequestGithubToken,
  onOpenGlobalSettings,
  onPullDiverged,
  onOpenUpdateFromMain,
  onOpenAgentInSettings,
  onOpenProjectSettings,
  agentPresence,
  agentsRosterOpen,
  setAgentsRosterOpen,
  themeMenuOpen,
  setThemeMenuOpen,
  synthesisStatusOpen,
  setSynthesisStatusOpen,
}: TopChromeProps) {
  // WTS-FR-BYBD: each selector keeps its own overlays to itself, so a remount is
  // what closes them when the worktree gone dialog opens.
  const rootGone = useGoneActiveRoot() !== null;

  // SNV-FR-HMCZ: both side tracks take the width of the wider cluster, so the
  // search bar between them is on the window's midline.
  const clusters = useMirroredClusterWidth<HTMLDivElement, HTMLDivElement>();

  return (
    <div className="top-chrome" style={clusters.style}>
      <div className="top-chrome__left" ref={clusters.leftRef}>
        <div className="top-chrome__brand">
          <AppIcon size={16} />
          <span>Synthesis</span>
        </div>
        <span className="sep--v" style={{ height: 16 }} />
        {/* SNV-FR-17: the project label is a working recent-projects switcher. */}
        <ProjectSwitcher
          projectName={projectName}
          projectPath={projectPath}
          onSwitch={onSwitchProject}
          onBeforeSwitch={onBeforeSwitchProject}
          onOpenAnother={onOpenAnother}
          onMove={onMoveProject}
          onOpen={onOverlayOpening}
          resolveOnly={resolveProjects}
        />
        {/* SNV-FR-32: second and third in the leading cluster — the project
            switcher names which repository is open, the selector names which of
            its checkouts is active, and the refresh control beside it brings the
            branch list back into agreement with the remote. Both the selector and
            the refresh control render only inside a Git repository (WTS-FR-02 /
            WTS-FR-29), in which case the search bar follows the switcher
            directly. */}
        <WorktreeSelector
          key={`worktrees-${rootGone}`}
          active={activeWorktree}
          onSwitch={onSwitchWorktree}
          // WTS-FR-05 / NAW-FR-01: opening this dropdown closes the search
          // overlay and every other floating overlay rather than coexisting
          // with them.
          onOpen={() => {
            setSearchOpen(false);
            onOverlayOpening();
          }}
          // WTS-FR-35: the two routes out of a remote leg that resolved no
          // credential — a picker to choose between stored tokens, or the place
          // one is added when there are none.
          onRequestGithubToken={onRequestGithubToken}
          onOpenGlobalSettings={onOpenGlobalSettings}
          onPullDiverged={onPullDiverged}
          onOpenUpdateFromMain={onOpenUpdateFromMain}
          onOpenRun={onOpenRun}
        />
        {/* UFM-FR-FPQD / SNV-FR-32: after the pull control and before Push,
            only while the active branch stands behind the remote default
            branch (UFM-FR-QCSR). */}
        {onOpenUpdateFromMain && (
          <UpdateFromMainControl
            inRepository={activeWorktree !== null}
            onOpen={onOpenUpdateFromMain}
            onOpenRun={onOpenRun}
          />
        )}
        {/* GIT-FR-XXLE / SNV-FR-32: immediately after the refresh control and
            before the work stream selector, under the condition the selector is
            rendered. It starts the one push the Git and Commits panels share. */}
        <PushControl
          inRepository={activeWorktree !== null}
          onRequestGithubToken={onRequestGithubToken}
          onOpenGlobalSettings={onOpenGlobalSettings}
        />
        {/* WSS-FR-JVUF: immediately after the Push control, and only
            inside a Git repository — a stream is a checkout of the same
            repository, and the author moves between the two the same way. */}
        <WorkStreamSelector
          key={`streams-${rootGone}`}
          inRepository={activeWorktree !== null}
          activeBranch={activeWorktree?.branch ?? null}
          // WSS-FR-XZRD / SNV-FR-56: opening this dropdown closes the search
          // overlay and every other floating overlay rather than coexisting.
          onOpen={() => {
            setSearchOpen(false);
            onOverlayOpening();
          }}
          onActivate={async (path) => {
            const outcome = await onSwitchWorktree(() =>
              api.activateWorktree(path),
            );
            if (outcome.ok) return { ok: true as const };
            return { ok: false as const, error: outcome.cancelled ? undefined : outcome.error };
          }}
          onCreatePullRequest={onCreatePullRequest}
          onOpenChanges={onOpenChanges}
          onOpenRun={onOpenRun}
        />
      </div>

      {/* SCH-FR-01: the universal search input and its overlay. */}
      <TopChromeSearch
        searchOpen={searchOpen}
        setSearchOpen={setSearchOpen}
        onOpenSearchResults={onOpenSearchResults}
        onActivateSearchHit={onActivateSearchHit}
      />

      <div className="top-chrome__right" ref={clusters.rightRef}>
        {projectTabs}
        {/* SNV-FR-59 / SSC-FR-AXMD: the synthesis status control comes first in
            the trailing cluster, immediately before the agents control, and is
            in the page only while it has text. */}
        <SynthesisStatusControl
          open={synthesisStatusOpen}
          onOpenChange={setSynthesisStatusOpen}
          onOverlayOpening={() => {
            setSearchOpen(false);
            onOverlayOpening();
          }}
        />
        {agentPresence?.(() => {
          setSearchOpen(false);
          onOverlayOpening();
        })}
        {/* SNV-FR-59: the trailing cluster holds the agents control and then the
            theme selector, in that fixed order — the two things that belong to
            the author rather than to the repository. The control is present
            whenever a project is open, whether or not that project has any
            agent (AGT-FR-02); its count, its roster, and everything the roster
            offers are owned by `AGT-agents.md`. */}
        <AgentsChromeControl
          // SNV-FR-56: the roster is a floating overlay of the main window, so
          // opening it closes every other.
          onOverlayOpening={onOverlayOpening}
          onOpenAgentInSettings={onOpenAgentInSettings}
          onOpenProjectSettings={onOpenProjectSettings}
          open={agentsRosterOpen}
          onOpenChange={setAgentsRosterOpen}
        />
        {/* SNV-FR-15 / SNV-FR-16: a light/dark/system selector that mirrors the
            Global settings Appearance section and edits the same shared
            user-global preference. */}
        <ThemeSelector
          themePref={themePref}
          onSelectTheme={onSelectTheme}
          // SNV-FR-56: the dropdown is a floating overlay of the main window,
          // so opening it closes every other.
          open={themeMenuOpen}
          onOpenChange={setThemeMenuOpen}
          onOverlayOpening={() => {
            setSearchOpen(false);
            onOverlayOpening();
          }}
        />
      </div>
    </div>
  );
}

/**
 * SNV-FR-03 / SNV-FR-44: the activity bar contains one toggle per panel surface
 * and nothing else, in two clusters. The **leading** cluster, flush to the top,
 * drives the vertical panel; the **trailing** cluster, flush to the foot above
 * the status bar, drives the bottom panel. Which zone a toggle drives is what
 * decides its cluster.
 *
 * The Global settings and Project settings entry points are deliberately absent
 * — they live in the status bar's leading region (STB-FR-04 / OVW-FR-07), which
 * is their only route.
 */
interface ActivityToggleProps {
  label: string;
  active: boolean;
  side: "left" | "right";
  onClick: () => void;
  disabled?: boolean;
  /**
   * SNV-FR-70: the needs-attention emphasis this toggle is carrying, drawn on
   * `NTF-notifications.md`'s behalf. The strip draws what that facility holds
   * and decides none of it: the toggle tracks no attention state of its own and
   * reads no run record.
   */
  attention?: TabAttention;
  children: React.ReactNode;
}

/**
 * One toggle: an icon-only button whose only label is its tooltip (SNV-FR-49),
 * which is also its accessible name so the control is reachable without
 * hovering.
 */
function ActivityToggle({
  label,
  active,
  side,
  onClick,
  disabled,
  attention,
  children,
}: ActivityToggleProps) {
  return (
    <Tooltip label={label} side={side}>
      {(aria) => (
        <button
          type="button"
          className="activity-btn"
          data-active={active}
          data-attention={attention}
          disabled={disabled}
          onClick={onClick}
          {...aria}
          // SNV-FR-70 / NTF-FR-36: the accessible needs-attention state, so a
          // strip of nine icons still says in words which one wants the author.
          // Appended to the tooltip's own accessible name rather than replacing
          // it, so the control is still named for what it does.
          aria-label={
            attention
              ? `${aria["aria-label"] ?? label} — needs attention`
              : aria["aria-label"]
          }
        >
          {/* SNV-FR-70: always in the tree so the cluster reserves its space —
              a toggle taking or losing the mark must move no other toggle in
              the strip. */}
          <span className="activity-btn__attention" aria-hidden="true" />
          {children}
        </button>
      )}
    </Tooltip>
  );
}

interface ActivityBarProps {
  /** The vertical panel's bound surface, active only while it is shown. */
  panelSurface: PanelSurface;
  /** SNV-FR-45: a hidden panel marks none of its toggles active. */
  panelHidden: boolean;
  onSelectPanelSurface: (surface: PanelSurface) => void;
  bottomSurface: BottomSurface;
  bottomVisible: boolean;
  onSelectBottomSurface: (surface: BottomSurface) => void;
  /**
   * SNV-FR-48: History describes the active tab's artifact, so its toggle is
   * live only while a tab bound to one is active.
   */
  historyEnabled: boolean;
  /** SNV-FR-06: which edge the strip sits on, so tooltips face inward. */
  side: "left" | "right";
  /**
   * SNV-FR-70 / NTF-FR-39: the emphasis the Runs toggle carries, held by the
   * notification facility and passed through here. It is presentation and
   * nothing else: a marked toggle activates, opens, and hides the bottom panel
   * exactly as an unmarked one does, and nothing about it is persisted with the
   * layout (SNV-FR-08).
   */
  runsAttention?: TabAttention;
}

export function ActivityBar({
  panelSurface,
  panelHidden,
  onSelectPanelSurface,
  bottomSurface,
  bottomVisible,
  onSelectBottomSurface,
  historyEnabled,
  side,
  runsAttention,
}: ActivityBarProps) {
  const vertical = { hidden: panelHidden, surface: panelSurface };
  const bottom = { hidden: !bottomVisible, surface: bottomSurface };
  return (
    <div className="activity-bar">
      <div className="activity-bar__cluster">
        <ActivityToggle
          label="Project"
          side={side}
          active={isToggleActive(vertical, "library")}
          onClick={() => onSelectPanelSurface("library")}
        >
          <Icon.Book size={16} />
        </ActivityToggle>
        {/* HPN-FR-AJKG / SNV-FR-PDJY: the HLD sits immediately after Project. */}
        <ActivityToggle
          label="HLD"
          side={side}
          active={isToggleActive(vertical, "hld")}
          onClick={() => onSelectPanelSurface("hld")}
        >
          <Icon.Compass size={16} />
        </ActivityToggle>
        {/* DPN-FR-KYSK / SNV-FR-UCJH: Documents sits immediately after HLD
            and before Notes — the reference files of the project, beside the
            project's own content. It is not the default selection on project
            open (OVW-FR-05). */}
        <ActivityToggle
          label="Documents"
          side={side}
          active={isToggleActive(vertical, "documents")}
          onClick={() => onSelectPanelSurface("documents")}
        >
          <Icon.Documents size={16} />
        </ActivityToggle>
        <ActivityToggle
          label="Notes"
          side={side}
          active={isToggleActive(vertical, "notes")}
          onClick={() => onSelectPanelSurface("notes")}
        >
          <Icon.Notes size={16} />
        </ActivityToggle>
        {/* CMP-FR-01: Comments sits immediately below Notes in the leading
            cluster (SNV-FR-44) — the project-wide index of the conversations the
            Editor's rail shows one artifact of at a time. */}
        <ActivityToggle
          label="Comments"
          side={side}
          active={isToggleActive(vertical, "comments")}
          onClick={() => onSelectPanelSurface("comments")}
        >
          <Icon.Comment size={16} />
        </ActivityToggle>
        {/* DRP-FR-01: Tasks — the artifacts being developed before they exist
            in the project, which is the one vertical-panel surface that lists
            content the Library deliberately cannot see (ASC-FR-09). It sits
            with the surfaces describing the project's own content, above the
            one describing its Git state. */}
        <ActivityToggle
          label="Tasks"
          side={side}
          active={isToggleActive(vertical, "drafts")}
          onClick={() => onSelectPanelSurface("drafts")}
        >
          <Icon.Layers size={16} />
        </ActivityToggle>
        {/* CHG-FR-01 / SNV-FR-44: Changes closes the leading cluster,
            immediately above the Git toggle at the foot of the strip — the
            working tree it lists and the repository that panel drives are one
            subject, read top to bottom. It is not the default selection on
            project open — the Library is (OVW-FR-05). */}
        <ActivityToggle
          label="Commits"
          side={side}
          active={isToggleActive(vertical, "changes")}
          onClick={() => onSelectPanelSurface("changes")}
        >
          <Icon.Diff size={16} />
        </ActivityToggle>
        {/* SNV-FR-PULG / TRM-FR-DQYZ: Terminals closes the leading cluster. It
            is not rendered on Windows. */}
        {!projectIsOnWindows() && (
          <ActivityToggle
            label="Terminals"
            side={side}
            active={isToggleActive(vertical, "terminals")}
            onClick={() => onSelectPanelSurface("terminals")}
          >
            <Icon.TerminalPrompt size={16} />
          </ActivityToggle>
        )}
      </div>

      {/* SNV-FR-44: the bottom-panel cluster, anchored to the foot of the strip
          immediately above the status bar. */}
      <div className="activity-bar__cluster activity-bar__cluster--bottom">
        <ActivityToggle
          label="Runs"
          side={side}
          active={isToggleActive(bottom, "runs")}
          attention={runsAttention}
          onClick={() => onSelectBottomSurface("runs")}
        >
          <Icon.Terminal size={16} />
        </ActivityToggle>
        {/* LOG-FR-01 / SNV-FR-44: Logs sits beside Runs at the head of the
            trailing cluster — the two surfaces that stream lines as they are
            produced. Its toggle is enabled whenever a project is open, whatever
            the active tab is, because a diagnostic record is about the
            application rather than about the open artifact. */}
        <ActivityToggle
          label="Logs"
          side={side}
          active={isToggleActive(bottom, "logs")}
          onClick={() => onSelectBottomSurface("logs")}
        >
          <Icon.Code size={16} />
        </ActivityToggle>
        {/* SNV-FR-48: greyed out with no artifact-bound tab active, but it still
            reads as active while the panel is showing History — the strip says
            where the panel is even when you cannot steer it there. */}
        <ActivityToggle
          label={
            historyEnabled ? "History" : "History: open a document or a Flow first"
          }
          side={side}
          disabled={!historyEnabled}
          active={isToggleActive(bottom, "history")}
          onClick={() => onSelectBottomSurface("history")}
        >
          <Icon.History size={16} />
        </ActivityToggle>
        {/* SNV-FR-44: Git closes the trailing cluster, sitting at the very foot
            of the strip immediately above the status bar — the surface whose
            branch, staging, and sync state that bar reports (per
            `STB-status-bar.md`), reachable at the corner of the window. */}
        <ActivityToggle
          label="Git"
          side={side}
          active={isToggleActive(bottom, "git")}
          onClick={() => onSelectBottomSurface("git")}
        >
          <Icon.Branch size={16} />
        </ActivityToggle>
      </div>
    </div>
  );
}

interface PanelResizerProps {
  /**
   * SNV-FR-37: the splitter exists only while the panel renders content at full
   * width. A collapsed or hidden panel has no boundary to drag, so nothing is
   * rendered — no resize cursor, no drag target.
   */
  resizable: boolean;
  dragging: boolean;
  onResizeStart: (event: { clientX: number; preventDefault?: () => void }) => void;
}

/**
 * SNV-FR-33: the vertical panel's resize handle — a full-height splitter on the
 * boundary between the panel and the main viewport, presenting a
 * horizontal-resize cursor and moving the boundary live as it is dragged.
 *
 * Rendered inside `.vpanel` (which is `position: relative`) rather than as a
 * grid track of its own: a track would have to be added to `grid-template-areas`
 * in three places, and the handle needs to overlap the panel's 1px border to be
 * comfortably clickable anyway. `role="separator"` with an orientation makes it
 * announce as what it is rather than as an unlabelled div.
 */
export function PanelResizer({
  resizable,
  dragging,
  onResizeStart,
}: PanelResizerProps) {
  if (!resizable) return null;
  return (
    <div
      className="vpanel__resizer"
      data-testid="vpanel-resizer"
      data-dragging={dragging}
      role="separator"
      aria-orientation="vertical"
      aria-label="Resize panel"
      onPointerDown={onResizeStart}
    />
  );
}

interface BottomPanelResizerProps {
  dragging: boolean;
  onResizeStart: (event: { clientY: number; preventDefault?: () => void }) => void;
}

/**
 * SNV-FR-50: the bottom panel's resize handle — a full-width splitter on the
 * boundary between the main viewport and the panel, presenting a
 * vertical-resize cursor and moving the boundary live as it is dragged.
 *
 * Rendered inside `.bottom-panel` (which is `position: relative`) for the same
 * reason `PanelResizer` lives inside `.vpanel`: a grid track of its own would
 * have to be threaded through `grid-template-areas` in three places, and the
 * handle needs to overlap the panel's 1px top border to be comfortably
 * clickable. It exists only while the panel does, so SNV-FR-53's "no splitter
 * while hidden" falls out of the panel not being rendered at all.
 */
export function BottomPanelResizer({
  dragging,
  onResizeStart,
}: BottomPanelResizerProps) {
  return (
    <div
      className="bottom-panel__resizer"
      data-testid="bottom-panel-resizer"
      data-dragging={dragging}
      role="separator"
      aria-orientation="horizontal"
      aria-label="Resize bottom panel"
      onPointerDown={onResizeStart}
    />
  );
}

interface VPanelProps {
  surface: PanelSurface;
  /** TRM-FR-LAZH: what the Terminals panel needs from the shell. */
  terminals?: Pick<TerminalsPanelProps, "activeWorktreePath" | "onOpenTerminal">;
  /** HPN-FR-AJKG: what the HLD panel needs from the shell. */
  hld?: HldPanelProps;
  onOpenArtifact: (node: OpenableArtifact) => void;
  // LCM-FR-05: jump from a Library context menu to an artifact's Notes scope.
  onShowNotes: (artifact: OpenableArtifact) => void;
  // NTS-FR-11: follow a Notes group header to its artifact — revealed in the
  // Library and opened in its natural surface.
  onRevealArtifact: (artifact: OpenableArtifact) => void;
  // LCM-FR-10: open the New File modal with a Library folder as its starting
  // location.
  onNewFile: (folder: TreeNode) => void;
  // LCM-FR-08: start a task whose destination root is a Library folder.
  onNewArtifact: (folder: TreeNode) => void;
  // LCM-FR-09: open the New Folder modal with a Library folder as its starting
  // parent.
  onNewFolder: (folder: TreeNode) => void;
  /**
   * The pending reveal-and-select, or null. Named for the panel it addresses, so
   * a request for a surface that is not the one on screen is simply not passed
   * down (LIB-FR-18, DRP-FR-34, CHG-FR-54).
   *
   * Two unrelated routes produce one: a creation (NFI-FR-12 / NFW-FR-11 /
   * NAW-FR-10 / NTS-FR-11), and the active tab being followed (SNV-FR-64).
   */
  panelReveal: PanelRevealRequest | null;
  // DRP-FR-09: open a task in its New Artifact tab, or focus the open one.
  onOpenTask: (task: { id: string; name: string }) => void;
  // DRP-FR-06 / DRP-FR-26: create a task and open it. The pinned affordance
  // passes no folder; a folder's New Task passes the tasks folder to file it
  // in, which is separate from the task's graduation destination root.
  /**
   * DRP-FR-06 / DRP-FR-26 / DRP-FR-36: create a task, open it, and resolve it
   * so the Tasks panel can put its row straight into rename mode.
   */
  onCreateTask: (
    folder?: string,
  ) => Promise<{ id: string; name: string } | null> | void;
  // DRP-FR-12: a deleted task's tab closes with it.
  onTaskDeleted: (id: string) => void;
  // DRP-FR-11 / NAW-FR-04: a task renamed from the panel renames its tab too —
  // the strip's label follows the task's name wherever the rename came from.
  onTaskRenamed: (id: string, name: string) => void;
  /**
   * DRP-FR-18: the panel moved a task's status, so an open New Artifact tab
   * re-reads its record and follows the change into or out of its archived
   * marker — without the tab closing (NAW-FR-16).
   */
  onTaskChanged: () => void;
  /**
   * DRP-FR-35 / GRU-FR-MYFA: go to a task's graduation run. The panel routes to
   * it and renders none of it — a run is acted on where runs are.
   */
  onOpenRun: (runId: string) => void;
  /** DRP-FR-YYZU: open the start dialog for a GitHub-shadow task. */
  onGraduateTask?: (taskId: string, taskName: string) => void;
  // DRP-FR-05: bumped whenever the task set moves, so the panel reloads.
  tasksRevision: number;
  // NTS-FR-02: the entity the Notes panel's entity position binds to.
  activeEntity: NotesEntity | null;
  // CMP-FR-10 / NTS-FR-26: the one route that reveals a discussion, called by a
  // Comments row and by a note's Discuss.
  onRevealDiscussion: (reveal: DiscussionReveal) => void;
  // NTS-FR-30: the backend reported a note and its discussion deleted.
  onNoteDeleted?: (noteId: string) => void;
  // CHG-FR-18: open a Diff tab for a changed file under the active comparison.
  onOpenDiff: (target: DiffTarget) => void;
  // CHG-FR-39 / CMW-FR-03 / CHG-FR-41: open the commit message window carrying
  // the commit set, resolving with the outcome of the commit made from it — the
  // commit and the paths it recorded (GTC-FR-19) — or null if it was dismissed
  // or refused.
  onRequestCommitMessage?: (
    files: CommitFile[],
    hidden: CommitFile[],
  ) => Promise<CommitOutcome | null>;
  // CHG-FR-59 – CHG-FR-63: confirm and perform a rollback of the checked set,
  // resolving with the backend's per-path outcome or null if it was dismissed.
  onRequestRollback?: (
    files: RollbackFile[],
    onConfirmed: () => void,
  ) => Promise<RollbackResult | null>;
  // CHG-FR-45 / GHA-FR-16: a push blocked on token selection opens the picker.
  onRequestGithubToken?: () => Promise<boolean>;
  // CHG-FR-45 / GHA-FR-19: no token stored at all — route to where one is added.
  onOpenGlobalSettings?: () => void;
  // CHG-FR-UPFP: open the Create a PR window for the current branch.
  onCreatePullRequest?: (source: PullRequestSource) => void;
  // SNV-FR-67: the Commits panel publishes each comparison it loads, so the
  // shell can resolve a Diff tab's file before activating that panel.
  onChangeSetLoaded?: (paths: string[]) => void;
  // LIB-FR-VMAQ: the Project panel's View map button opens the Map tab.
  onViewSpecMap?: () => void;
  // DPN-FR-CDFO: open a document in its viewer tab, or focus the open one.
  onOpenDocument?: (entry: DocumentEntry) => void;
  // DPN-FR-ZHEJ: the documents a source removal took out of the collection.
  onDocumentsRemoved?: (documentIds: string[]) => void;
  // DPN-FR-ZMBQ / SNV-FR-56: the Add documents choice closes the other overlays.
  onOverlayOpening?: () => void;
  // DPN-FR-AREM: the project whose Documents panel state is saved and restored.
  projectKey?: string;
}

export function VPanel({
  surface,
  onOpenArtifact,
  onShowNotes,
  onRevealArtifact,
  onNewFile,
  onNewArtifact,
  onNewFolder,
  panelReveal,
  activeEntity,
  onRevealDiscussion,
  onNoteDeleted,
  onOpenDiff,
  onRequestCommitMessage,
  onRequestRollback,
  onRequestGithubToken,
  onOpenGlobalSettings,
  onCreatePullRequest: onCreatePullRequestFromPanel,
  onChangeSetLoaded,
  onViewSpecMap,
  onOpenTask,
  onCreateTask,
  onTaskDeleted,
  onTaskRenamed,
  onTaskChanged,
  onOpenRun,
  onGraduateTask,
  tasksRevision,
  onOpenDocument,
  onDocumentsRemoved,
  onOverlayOpening,
  terminals,
  hld,
  projectKey,
}: VPanelProps) {
  // LIB-FR-14 … LIB-FR-17: the Library's expand/filter state lives here rather
  // than inside `Library`, because choosing another surface below unmounts that
  // component and the state has to outlive it (LIB-FR-06). This component's own
  // lifetime is one project + one content root — `App` remounts the shell
  // subtree when either changes — which is also the boundary a pending write
  // must not cross (PSS-FR-16).
  const libraryPanel = useLibraryPanelState();
  // NTS-FR-09 / NTS-FR-13: the Notes panel's selector position and filter text
  // live here for the same reason, and for a stronger one — the position is
  // sticky across a panel switch, which is exactly what unmounts `<Notes>`.
  const notesPanel = useNotesPanelState();
  // CMP-FR-15: the filter text is session memory and survives a panel switch,
  // which is exactly what unmounts `<Comments>`.
  const commentsPanel = useCommentsPanelState();
  // DRP-FR-14: the status filter, the filter text and the set of expanded
  // folders survive a panel switch — which is exactly what unmounts
  // `<TasksPanel>` — so they live here, persisted per worktree (PSS-FR-20).
  const tasksPanel = useTasksPanelState();

  if (surface === "hld" && hld) return <HldPanel {...hld} />;
  if (surface === "documents")
    return (
      <DocumentsPanel
        onOpenDocument={(entry) => onOpenDocument?.(entry)}
        onDocumentsRemoved={(ids) => onDocumentsRemoved?.(ids)}
        onOverlayOpening={onOverlayOpening}
        projectKey={projectKey}
      />
    );
  if (surface === "drafts")
    return (
      <TasksPanel
        panel={tasksPanel}
        onOpenTask={onOpenTask}
        onCreateTask={onCreateTask}
        onTaskDeleted={onTaskDeleted}
        onTaskRenamed={onTaskRenamed}
        onTaskChanged={onTaskChanged}
        revision={tasksRevision}
        reveal={panelReveal?.panel === "drafts" ? panelReveal : null}
        onOpenRun={onOpenRun}
        onGraduateTask={onGraduateTask}
      />
    );
  if (surface === "changes")
    return (
      <Changes
        reveal={panelReveal?.panel === "changes" ? panelReveal : null}
        onChangeSetLoaded={onChangeSetLoaded}
        onOpenDiff={onOpenDiff}
        onRequestCommitMessage={onRequestCommitMessage}
        onRequestRollback={onRequestRollback}
        onRequestGithubToken={onRequestGithubToken}
        onOpenGlobalSettings={onOpenGlobalSettings}
        onCreatePullRequest={onCreatePullRequestFromPanel}
      />
    );
  if (surface === "comments")
    return <Comments panel={commentsPanel} onReveal={onRevealDiscussion} />;
  if (surface === "terminals" && terminals && !projectIsOnWindows())
    return (
      <TerminalsPanel
        {...terminals}
        reveal={panelReveal?.panel === "terminals" ? panelReveal : null}
        onOverlayOpening={onOverlayOpening}
      />
    );
  if (surface === "notes")
    return (
      <Notes
        panel={notesPanel}
        entity={activeEntity}
        // NTS-FR-11: a group header follows to its artifact by the same routing
        // the Library click-through uses.
        onOpenArtifact={onRevealArtifact}
        // NTS-FR-26: Discuss opens or focuses the note's conversation tab.
        onReveal={onRevealDiscussion}
        onNoteDeleted={onNoteDeleted}
      />
    );
  return (
    <Library
      panel={libraryPanel}
      onOpenArtifact={onOpenArtifact}
      onShowNotes={onShowNotes}
      onNewFile={onNewFile}
      onNewArtifact={onNewArtifact}
      onNewFolder={onNewFolder}
      reveal={panelReveal?.panel === "library" ? panelReveal : null}
      onViewSpecMap={onViewSpecMap}
      // LCM-FR-XWFO, LCM-FR-NJVW: the Terminal Tab entry of Open In.
      onOpenTerminal={terminals?.onOpenTerminal}
      hasActiveWorktree={terminals?.activeWorktreePath != null}
    />
  );
}
