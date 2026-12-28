/**
 * How one row of the Tasks panel's tree is drawn — a task, and a folder with
 * whatever it holds beneath it (DRP-FR-09, DRP-FR-20, DRP-FR-22, DRP-FR-31).
 *
 * Built from a context the panel hands over rather than from props, because a
 * row reads almost everything the panel holds: which rows are busy, which is
 * being dragged, what the filter admits, and every action a menu entry
 * invokes. Threading forty props through two recursive renderers would say
 * nothing the context does not, and would have to be restated at each level of
 * the recursion.
 */
import { isImeComposing } from "../imeComposition";
import type React from "react";

import { PlanThisEntry } from "./PlanThisEntry";
import { Icon } from "./icons";
import { formatRelative } from "./ProjectPicker";
import { stateLabel } from "../state/graduation";
import { AnchoredMenu } from "./TasksPanelParts";
import { openOpenSpecChange } from "../state/openspec/changeRoutes";
import {
  decompositionSuffix,
  originalNameOf,
  SequenceBadge,
  SupersededBadge,
} from "./tasksRowBadges";
import { DRAG_TYPE, folderName, ROOT } from "./tasksTree";
import type { TaskMatches, MenuAnchor, TreeItem } from "./tasksTree";
import type { TasksPanel as TasksPanelState } from "../hooks/useTasksPanelState";
import { isGithubShadow } from "../types";
import type { TaskFolder, TaskSummary } from "../types";
import { isDoneState } from "../types/graduation";

/** DRP-FR-NPZO: why an entry of a GitHub-shadow row is disabled. */
const SHADOW_REASON =
  "This change mirrors a GitHub issue, so it cannot be renamed, moved, archived, or deleted";

/** The one floating surface open at a time (DRP-FR-16). */
export type Overlay =
  | { kind: "task-menu"; id: string }
  | { kind: "folder-menu"; path: string }
  | { kind: "root-menu" }
  | { kind: "task-delete"; id: string }
  /** DRP-FR-KDVX: the task's statistics modal (`DFI-task-information.md`). */
  | { kind: "task-information"; id: string }
  | { kind: "folder-delete"; path: string }
  | { kind: "move"; item: TreeItem };

/** The one inline edit open at a time. */
export type Inline =
  | { kind: "rename-task"; id: string }
  | { kind: "rename-folder"; path: string }
  | { kind: "new-folder"; parent: string };

export interface TaskRowContext {
  panel: TasksPanelState;
  childFolders: Map<string, TaskFolder[]>;
  tasksByFolder: Map<string, TaskSummary[]>;
  matches: TaskMatches;
  admitsTask: (task: TaskSummary) => boolean;
  folderVisible: (path: string) => boolean;
  isExpanded: (path: string) => boolean;
  toggleFolder: (path: string) => void;

  selected: string | null;
  setSelected: (key: string | null) => void;
  busy: ReadonlySet<string>;
  rowErrors: ReadonlyMap<string, string>;

  overlay: Overlay | null;
  setOverlay: (next: Overlay | null) => void;
  openOverlay: (
    next: Overlay | null,
    at?: { anchor: MenuAnchor; row: HTMLElement },
  ) => void;
  openRowMenu: (
    e: React.MouseEvent | React.KeyboardEvent,
    next: Overlay,
    row: HTMLElement,
  ) => void;
  isMenuKey: (e: React.KeyboardEvent) => boolean;
  anchor: MenuAnchor | null;

  inline: Inline | null;
  inlineText: string;
  setInlineText: (next: string) => void;
  inlineError: string | null;
  setInlineError: (next: string | null) => void;
  /** The field is read-only while its commit is in flight. */
  inlineCommitting: boolean;
  inlineRef: React.RefObject<HTMLInputElement | null>;
  openInline: (next: Inline, seed: string) => void;
  closeInline: () => void;
  commitInline: () => Promise<void>;

  dragging: TreeItem | null;
  setDragging: (item: TreeItem | null) => void;
  dropTarget: string | null;
  setDropTarget: (path: string | null) => void;
  moveRefusal: (item: TreeItem, destination: string) => string | null;
  dropHandlers: (destination: string) => {
    onDragOver: (e: React.DragEvent) => void;
    onDragLeave: (e: React.DragEvent) => void;
    onDrop: (e: React.DragEvent) => void;
  };

  doOpenTask: (task: TaskSummary) => void;
  doNewTask: (folder: string) => Promise<void>;
  doNewFolder: (parent: string) => void;
  toggleArchived: (task: TaskSummary) => Promise<void>;
  moveFocusBy: (from: HTMLElement, step: 1 | -1) => void;
  onOpenRun?: (runId: string) => void;
  /** DRP-FR-YYZU: open the start dialog for a GitHub-shadow task. */
  onGraduateTask?: (taskId: string, taskName: string) => void;
  /** DRP-FR-YYZU: open the issue a GitHub-shadow task mirrors. */
  openShadowIssue: (task: TaskSummary) => void;
  /** DRP-FR-MZEA: open the issue of the task's newest publication record. */
  openPublishedIssue: (task: TaskSummary) => void;
}

export function makeRowRenderers(ctx: TaskRowContext) {
  const {
    panel,
    childFolders,
    tasksByFolder,
    matches,
    admitsTask,
    folderVisible,
    isExpanded,
    toggleFolder,
    selected,
    setSelected,
    busy,
    rowErrors,
    overlay,
    setOverlay,
    openOverlay,
    openRowMenu,
    isMenuKey,
    anchor,
    inline,
    inlineText,
    setInlineText,
    inlineError,
    setInlineError,
    inlineCommitting,
    inlineRef,
    openInline,
    closeInline,
    commitInline,
    dragging,
    setDragging,
    dropTarget,
    setDropTarget,
    moveRefusal,
    dropHandlers,
    doOpenTask,
    doNewTask,
    doNewFolder,
    toggleArchived,
    moveFocusBy,
    onOpenRun,
    onGraduateTask,
    openShadowIssue,
    openPublishedIssue,
  } = ctx;

  const menuEntry = (
    label: string,
    icon: React.ReactNode,
    onClick: () => void,
    danger = false,
    /**
     * DRP-FR-33: an inconsistent task's entries render disabled rather than
     * being hidden, so the menu keeps its shape and the author reads what is
     * unavailable rather than wondering where it went.
     */
    disabled = false,
    /** DRP-FR-NPZO: the reason a disabled entry states. */
    reason?: string,
  ) => (
    <div
      role="menuitem"
      tabIndex={disabled ? -1 : 0}
      aria-disabled={disabled || undefined}
      title={disabled ? reason : undefined}
      className={[
        danger ? "menu-item menu-item--danger" : "menu-item",
        disabled ? "menu-item--disabled" : "",
      ]
        .filter(Boolean)
        .join(" ")}
      onClick={disabled ? undefined : onClick}
      onKeyDown={(e) => {
        if (disabled) return;
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          onClick();
        }
      }}
    >
      {icon}
      {label}
    </div>
  );

  const inlineField = (label: string, onCancel: () => void) => (
    <span className="tasks-tree__field">
      <input
        ref={inlineRef}
        className="input input--sm"
        aria-label={label}
        value={inlineText}
        // DRP-FR-11 / DRP-FR-23 / DRP-FR-24: the name that is being committed
        // does not change under the commit.
        readOnly={inlineCommitting}
        aria-busy={inlineCommitting || undefined}
        onChange={(e) => {
          setInlineText(e.target.value);
          setInlineError(null);
        }}
        onClick={(e) => e.stopPropagation()}
        onKeyDown={(e) => {
          e.stopPropagation();
          if (e.key === "Enter" && !isImeComposing(e)) void commitInline();
          if (e.key === "Escape" && !isImeComposing(e)) onCancel();
        }}
      />
      {inlineError && (
        <p className="t-ui-xs tasks-tree__error" role="alert">
          {inlineError}
        </p>
      )}
    </span>
  );

  const renderTask = (task: TaskSummary, depth: number) => {
    const key = `task:${task.id}`;
    const item: TreeItem = {
      kind: "task",
      id: task.id,
      name: task.name,
      folder: task.folder ?? ROOT,
    };
    const renaming = inline?.kind === "rename-task" && inline.id === task.id;
    const locked = busy.has(key);
    const rowError = rowErrors.get(key);
    // DRP-FR-ZRJJ / DRP-FR-NPZO: a task that mirrors a GitHub issue.
    const shadow = isGithubShadow(task);
    const issue = task.githubIssue ?? null;
    const issueLabel = issue
      ? `${issue.repositoryOwner}/${issue.repositoryName}#${issue.issueNumber}`
      : "GitHub issue";
    /** DRP-FR-YYZU: why Graduate… is disabled, or null where it is enabled. */
    const graduateBlocked = task.graduation?.locked
      ? "An implementation run already holds this change"
      : task.status === "graduated"
        ? "This change has already been implemented"
        : null;
    return (
      // DRP-FR-09: the whole row is the target — its name, its file count, its
      // timestamp and the space around them. A row whose second line does
      // nothing is a row the author has to aim at the top half of.
      <div
        className="task-row"
        key={key}
        data-row-key={key}
        role="treeitem"
        aria-level={depth + 1}
        aria-selected={selected === key}
        aria-label={`Change ${task.name}${
          task.status === "archived"
            ? ", archived"
            : task.status === "graduated"
              ? ", implemented"
              : task.status === "published"
                ? ", published"
                : task.status === "github_shadow"
                  ? ", GitHub issue"
                  : ""
        }${shadow ? `, mirrors ${issueLabel}` : ""}${
          task.graduation?.locked ? ", implementing" : ""
        }${decompositionSuffix(task)}`}
        tabIndex={0}
        // DRP-FR-NPZO: a GitHub-shadow row cannot be dragged.
        draggable={!locked && !renaming && !shadow}
        style={{ paddingLeft: depth * 12 }}
        onFocus={() => setSelected(key)}
        onClick={() => !renaming && doOpenTask(task)}
        onContextMenu={(e) => {
          // Always consumed, even while the row is locked: a right-click that
          // fell through would open the *root's* menu over the row the author
          // aimed at (DRP-FR-31 leaves the row itself inert, not the panel).
          e.preventDefault();
          e.stopPropagation();
          if (!locked)
            openRowMenu(e, { kind: "task-menu", id: task.id }, e.currentTarget);
        }}
        onDragStart={(e) => {
          if (shadow) {
            e.preventDefault();
            return;
          }
          // Guarded: a host that hands the handler no `dataTransfer` would
          // otherwise throw here and break the whole gesture before the panel
          // has recorded what is being dragged. The payload is only there
          // because Firefox will not start a drag without one — the panel
          // reads its own state rather than this. Its type is the panel's own
          // (DRAG_TYPE), so no text field takes the drop as text.
          if (e.dataTransfer) {
            e.dataTransfer.effectAllowed = "move";
            e.dataTransfer.setData(DRAG_TYPE, task.id);
          }
          setDragging(item);
        }}
        onDragEnd={() => {
          setDragging(null);
          setDropTarget(null);
        }}
        {...dropHandlers(task.folder ?? ROOT)}
        onKeyDown={(e) => {
          if (isMenuKey(e)) {
            if (!locked)
              openRowMenu(e, { kind: "task-menu", id: task.id }, e.currentTarget);
            return;
          }
          if (e.key === "Enter" || e.key === " ") {
            e.preventDefault();
            doOpenTask(task);
          }
          if (e.key === "ArrowDown" || e.key === "ArrowUp") {
            e.preventDefault();
            moveFocusBy(e.currentTarget, e.key === "ArrowDown" ? 1 : -1);
          }
        }}
      >
        <div className="task-row__head">
          {renaming ? (
            inlineField("Change name", closeInline)
          ) : (
            <span className="task-row__name" title={task.name}>
              <Icon.Diamond size={11} />
              <span className="task-row__label">{task.name}</span>
            </span>
          )}
          {/* DRP-FR-TQUB / DRP-FR-MZEA: a task whose publication store holds
              a record shows the publication marker, on every status. The
              marker is a link to the issue and changes nothing on the row's
              second line. */}
          {task.publication && (
            <button
              type="button"
              className="tasks-tree__badge tasks-tree__publication"
              data-testid="task-publication-marker"
              title={`Published · ${formatRelative(task.publication.publishedAt)}`}
              aria-label={`Published · ${formatRelative(task.publication.publishedAt)}`}
              onClick={(e) => {
                e.stopPropagation();
                openPublishedIssue(task);
              }}
              onKeyDown={(e) => {
                // Enter and Space activate the marker alone. On the row they
                // would also open the task (DRP-FR-09).
                if (e.key === "Enter" || e.key === " ") e.stopPropagation();
              }}
            >
              Published
            </button>
          )}
          {/* DRP-FR-08: an archived task is told apart where it sits rather
              than by being listed apart. No marker in the archived position,
              where every row would carry one. The published position admits
              every status, so it marks rows as all tasks does (DRP-FR-GBVS). */}
          {task.status === "archived" &&
            (panel.filter === "all" || panel.filter === "published") && (
              <span className="tasks-tree__badge" data-testid="task-archived-marker">
                archived
              </span>
            )}
          {/* DRP-FR-08: on the same terms, and for the same reason — a
              graduated task is told apart where it sits. It keeps its label in
              the **graduated** position too. */}
          {task.status === "graduated" &&
            (panel.filter === "all" ||
              panel.filter === "graduated" ||
              panel.filter === "published") && (
              <span
                className="tasks-tree__badge"
                data-testid="task-graduated-marker"
              >
                Implemented
              </span>
            )}
          {/* DRP-FR-08: a legacy `published` task states its own status. It
              stands in the **active** position (DRP-FR-07), so it keeps its
              label there beside the active rows. When it has a record, the
              publication marker above is that label (DRP-FR-TQUB). */}
          {task.status === "published" &&
            !task.publication &&
            (panel.filter === "all" || panel.filter === "active") && (
              <span
                className="tasks-tree__badge"
                data-testid="task-published-marker"
              >
                Published
              </span>
            )}
          {/* DRP-FR-KAWD / DRP-FR-AOLJ: the decomposition facts, on every
              status. The superseded marker stands after the status label. */}
          <SequenceBadge task={task} originalName={originalNameOf(task, tasksByFolder)} />
          <SupersededBadge task={task} />
          {/* DRP-FR-ZRJJ: a GitHub-shadow task carries a GitHub marker naming
              its repository and issue, and reads `GitHub issue` while its
              status is `github_shadow`. Once it reports `graduated` the
              Graduated marker above says so. */}
          {shadow && (
            <span
              className="tasks-tree__badge tasks-tree__badge--github"
              data-testid="task-github-marker"
              title={`Mirrors GitHub issue ${issueLabel}`}
            >
              <Icon.GitPull size={10} /> GitHub {issueLabel}
            </span>
          )}
          {shadow && task.status === "github_shadow" && (
            <span
              className="tasks-tree__badge"
              data-testid="task-github-task-marker"
            >
              GitHub issue
            </span>
          )}
          {/* DRP-FR-35: the graduation run this task is bound to, as the
              run's state in words. It is the route to the run rather than a
              second run surface — a graduation is acted on where it lives
              (GRU-FR-MYFA). */}
          {task.graduation && (
            <button
              className="tasks-tree__badge tasks-tree__badge--run"
              data-testid="task-graduation-marker"
              title="Go to this change's implementation run"
              onClick={(e) => {
                e.stopPropagation();
                onOpenRun?.(task.graduation!.runId);
              }}
            >
              {stateLabel(task.graduation.state)}
            </button>
          )}
        </div>
        <div className="task-row__meta t-ui-xs">
          {/* DRP-FR-33: an inconsistent task is marked distinctly and states
              that it cannot be opened. The row is never hidden and never
              silently repaired — the author is the one who decides what becomes
              of material that is not a task. */}
          {task.inconsistent && (
            <>
              <span
                className="task-row__inconsistent"
                data-testid="task-row-inconsistent"
                title="This change's storage is not the one prompt a change is, so it cannot be opened"
              >
                cannot be opened
              </span>
              <span aria-hidden="true">·</span>
            </>
          )}
          <span title={task.updatedAt}>{formatRelative(task.updatedAt)}</span>
          {/* DRP-FR-19: a change an agent has proposed and the author has not yet
              decided is visible from the panel whether or not that task's tab is
              open, and told apart from the build indicator because a build in
              flight is work happening and a proposal pending is work waiting. */}
          {task.hasPendingProposal && (
            <>
              <span aria-hidden="true">·</span>
              <span
                className="task-row__proposal"
                data-testid="task-row-proposal"
                title="An agent has proposed an edit to this change"
              >
                <Icon.Diff size={10} /> proposed edit
              </span>
            </>
          )}
        </div>

        {/* DRP-FR-17: a row that survived on the strength of its contents rather
            than its name says so. A row matched by its name carries no
            annotation — the reason is already on the row. */}
        {matches?.get(task.id) === "contents" && (
          <div className="task-row__match t-ui-xs">
            <Icon.Quote size={10} /> <span>matches text</span>
          </div>
        )}

        {rowError && (
          <p className="t-ui-xs tasks-tree__error" role="alert">
            {rowError}
          </p>
        )}

        {/* DRP-FR-10: exactly seven entries, and no folder action among them —
            with an eighth, Go to run, below a divider on a row a graduation
            run holds (DRP-FR-35). */}
        {overlay?.kind === "task-menu" && overlay.id === task.id && (
          <AnchoredMenu anchor={anchor} label={`Change actions for ${task.name}`}>
            {menuEntry("Open", <Icon.Doc size={12} />, () => {
              setOverlay(null);
              doOpenTask(task);
            })}
            {/* DRP-FR-KDVX: immediately after Open, because reading what a
                task cost is the second thing an author does with a row and
                the only other entry that changes nothing. Enabled on every
                task row without exception — active, archived, graduated, held
                by a run, and inconsistent alike — because it reads an account
                of the task rather than touching the task. */}
            {menuEntry("Information", <Icon.Info size={12} />, () =>
              openOverlay({ kind: "task-information", id: task.id }),
            )}
            {/* DRP-FR-NPZO / DRP-FR-YYZU: a GitHub-shadow row offers
                Graduate… and the route to its issue, and states why the
                entries that would change the task are unavailable. */}
            {shadow &&
              menuEntry(
                "Implement…",
                <Icon.Graduate size={12} />,
                () => {
                  setOverlay(null);
                  onGraduateTask?.(task.id, task.name);
                },
                false,
                graduateBlocked !== null,
                graduateBlocked ?? undefined,
              )}
            {shadow &&
              menuEntry(
                "Open issue on GitHub",
                <Icon.GitPull size={12} />,
                () => openShadowIssue(task),
                false,
                !issue,
                "This change names no issue address",
              )}
            {menuEntry(
              "Rename…",
              <Icon.Tag size={12} />,
              () => openInline({ kind: "rename-task", id: task.id }, task.name),
              false,
              task.inconsistent === true || shadow,
              shadow ? SHADOW_REASON : undefined,
            )}
            {menuEntry(
              "Move to Folder…",
              <Icon.Folder size={12} />,
              () => openOverlay({ kind: "move", item }),
              false,
              task.inconsistent === true || shadow,
              shadow ? SHADOW_REASON : undefined,
            )}
            {/* DRP-FR-DFGI: a change with an issue is work of the plan already. */}
            <PlanThisEntry
              source={{ kind: "task", taskId: task.id, name: task.name }}
              refusal={
                shadow
                  ? "This change mirrors a GitHub issue, so the plan holds it already"
                  : task.graduation
                    ? "This change has a run already"
                    : null
              }
              onDone={() => setOverlay(null)}
            >
              {(label, reason, run) =>
                menuEntry(label, <Icon.Boxes size={12} />, run, false, reason !== undefined, reason)
              }
            </PlanThisEntry>
            {menuEntry(
              task.status === "archived" ? "Restore" : "Archive",
              <Icon.Archive size={12} />,
              () => void toggleArchived(task),
              false,
              task.inconsistent === true || shadow,
              shadow ? SHADOW_REASON : undefined,
            )}
            {menuEntry(
              "Delete",
              <Icon.X size={12} />,
              () => openOverlay({ kind: "task-delete", id: task.id }),
              true,
              shadow,
              shadow ? SHADOW_REASON : undefined,
            )}
            {/* DRP-FR-35: the route to the run a graduation holds this row
                for, below a divider so it reads apart from the entries that
                act on the task itself. */}
            {task.graduation && (
              <>
                <div className="menu-sep" />
                {menuEntry("Go to run", <Icon.Graduate size={12} />, () => {
                  setOverlay(null);
                  onOpenRun?.(task.graduation!.runId);
                })}
                {/* DRP-FR-YGOU: a completed propose run's task opens the
                    change it wrote, on its stream. */}
                {task.graduation.openspecChange &&
                  isDoneState(task.graduation.state) &&
                  menuEntry("Open OpenSpec change", <Icon.Diff size={12} />, () => {
                    const change = task.graduation!.openspecChange!;
                    setOverlay(null);
                    openOpenSpecChange(
                      { kind: "stream", streamId: change.streamId },
                      change.name,
                    );
                  })}
              </>
            )}
          </AnchoredMenu>
        )}
      </div>
    );
  };

  const renderFolder = (folder: TaskFolder, depth: number): React.ReactNode => {
    const key = `folder:${folder.path}`;
    const name = folderName(folder.path);
    const item: TreeItem = { kind: "folder", path: folder.path };
    const expanded = isExpanded(folder.path);
    const renaming =
      inline?.kind === "rename-folder" && inline.path === folder.path;
    const locked = busy.has(key);
    const rowError = rowErrors.get(key);
    const refusal = dragging ? moveRefusal(dragging, folder.path) : null;
    const isTarget = dropTarget === folder.path && refusal === null;

    const kids = (childFolders.get(folder.path) ?? []).filter((f) =>
      folderVisible(f.path),
    );
    const rows = (tasksByFolder.get(folder.path) ?? []).filter(admitsTask);

    return (
      <div className="tasks-tree__group" key={key}>
        <div
          className={`tasks-tree__folder${isTarget ? " tasks-tree__folder--drop" : ""}`}
          data-row-key={key}
          data-drop-target={isTarget ? "true" : undefined}
          role="treeitem"
          aria-level={depth + 1}
          aria-expanded={expanded}
          aria-selected={selected === key}
          aria-label={`Folder ${name}`}
          tabIndex={0}
          draggable={!locked && !renaming}
          style={{ paddingLeft: depth * 12 }}
          onFocus={() => setSelected(key)}
          onClick={() => toggleFolder(folder.path)}
          onContextMenu={(e) => {
            e.preventDefault();
            e.stopPropagation();
            if (!locked)
              openRowMenu(
                e,
                { kind: "folder-menu", path: folder.path },
                e.currentTarget,
              );
          }}
          onKeyDown={(e) => {
            if (isMenuKey(e)) {
              if (!locked)
                openRowMenu(
                  e,
                  { kind: "folder-menu", path: folder.path },
                  e.currentTarget,
                );
              return;
            }
            if (e.key === "Enter" || e.key === " ") {
              e.preventDefault();
              toggleFolder(folder.path);
            }
            if (e.key === "ArrowRight" && !expanded) toggleFolder(folder.path);
            if (e.key === "ArrowLeft" && expanded) toggleFolder(folder.path);
            if (e.key === "ArrowDown" || e.key === "ArrowUp") {
              e.preventDefault();
              moveFocusBy(e.currentTarget, e.key === "ArrowDown" ? 1 : -1);
            }
          }}
          onDragStart={(e) => {
            if (e.dataTransfer) {
              e.dataTransfer.effectAllowed = "move";
              e.dataTransfer.setData(DRAG_TYPE, folder.path);
            }
            setDragging(item);
          }}
          onDragEnd={() => {
            setDragging(null);
            setDropTarget(null);
          }}
          {...dropHandlers(folder.path)}
        >
          <span className="tasks-tree__caret" aria-hidden="true">
            {expanded ? <Icon.Caret size={10} /> : <Icon.CaretRight size={10} />}
          </span>
          <span className="tasks-tree__icon" aria-hidden="true">
            {expanded ? <Icon.FolderOpen size={12} /> : <Icon.Folder size={12} />}
          </span>
          {renaming ? (
            inlineField("Folder name", closeInline)
          ) : (
            <span className="tasks-tree__name" title={name}>
              {name}
            </span>
          )}
        </div>

        {rowError && (
          <p
            className="t-ui-xs tasks-tree__error"
            role="alert"
            style={{ paddingLeft: depth * 12 + 14 }}
          >
            {rowError}
          </p>
        )}

        {/* DRP-FR-22: the two creation entries lead the menu as one cluster,
            separated by a divider from the three that act on the folder itself
            — exactly as the Library's creation cluster leads its own. */}
        {overlay?.kind === "folder-menu" && overlay.path === folder.path && (
          <AnchoredMenu anchor={anchor} label={`Folder actions for ${name}`}>
            {menuEntry("New change", <Icon.Diamond size={12} />, () =>
              void doNewTask(folder.path),
            )}
            {menuEntry("New Folder", <Icon.Folder size={12} />, () => {
              setOverlay(null);
              doNewFolder(folder.path);
            })}
            <div className="menu-sep" />
            {menuEntry("Rename", <Icon.Tag size={12} />, () =>
              openInline({ kind: "rename-folder", path: folder.path }, name),
            )}
            {menuEntry("Move to Folder…", <Icon.FolderOpen size={12} />, () =>
              openOverlay({ kind: "move", item }),
            )}
            {menuEntry(
              "Delete",
              <Icon.X size={12} />,
              () => openOverlay({ kind: "folder-delete", path: folder.path }),
              true,
            )}
          </AnchoredMenu>
        )}

        {expanded && (
          // DRP-FR-27: the whole of a folder's own region is its drop target,
          // not the one line its name sits on. A folder just created is empty,
          // so the only thing under the pointer is the affordance saying so —
          // and an item released there would otherwise bubble to the panel
          // background and be read as a drop on the implicit root. Rows inside
          // stop propagation, so a nested folder still wins over its parent.
          <div className="tasks-tree__children" role="group" {...dropHandlers(folder.path)}>
            {inline?.kind === "new-folder" && inline.parent === folder.path && (
              <div
                className="tasks-tree__folder"
                style={{ paddingLeft: (depth + 1) * 12 }}
              >
                <span className="tasks-tree__caret" aria-hidden="true">
                  <Icon.CaretRight size={10} />
                </span>
                <span className="tasks-tree__icon" aria-hidden="true">
                  <Icon.Folder size={12} />
                </span>
                {inlineField("New folder name", closeInline)}
              </div>
            )}
            {kids.map((child) => renderFolder(child, depth + 1))}
            {rows.map((task) => renderTask(task, depth + 1))}
            {/* DRP-FR-29: a folder holding nothing the current filters admit
                still renders, carrying a short line in place of its children
                rather than disappearing. */}
            {kids.length === 0 &&
              rows.length === 0 &&
              !(inline?.kind === "new-folder" && inline.parent === folder.path) && (
                <p
                  className="t-ui-xs tasks-tree__empty"
                  style={{ paddingLeft: (depth + 1) * 12 }}
                >
                  Nothing here yet.
                </p>
              )}
          </div>
        )}
      </div>
    );
  };

  return { menuEntry, inlineField, renderTask, renderFolder };
}
