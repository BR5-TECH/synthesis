/**
 * The document column of the task tab (`CRA-task-approval.md`
 * CRA-FR-BMKK through CRA-FR-QIDW, CRA-FR-TQQS, CRA-FR-WOSI): the place, the
 * kind, the citations, and the title of the selected task, its text
 * read-only on the page, and the profile block of the agents that implement
 * and review it.
 */
import { useEffect, useState, type ReactNode } from "react";

import * as api from "../../../api";
import { logInfo, logWarn } from "../../../logging";
import { openTaskTab } from "../../../state/decompositionRoutes";
import { factoryErrorCode } from "../../../state/factoryErrors";
import { showFactoryDone, showFactoryRefusal } from "../../../state/factoryToasts";
import { openOpenSpecChange } from "../../../state/openspec/changeRoutes";
import type {
  TaskText,
  FactoryItem,
  FactoryProfileRole,
  ProjectAgenticStageIntegrations,
} from "../../../types";
import { DocumentMarkdown } from "../../DocumentViewer/DocumentMarkdown";
import { taskKind, taskPath } from "./featureTasksModel";
import { profileOf, profileWords, sameReviewer } from "./tabModel";
import { useTasksRevision } from "./useTasksRevision";

/** The text of a task, as read for the document column. */
export interface TaskTextBody {
  title: string;
  /** Markdown parts, each with its heading where it has one. */
  parts: { heading: string | null; text: string }[];
}

/** CRA-FR-KRXA: read the text of a task. */
export async function readTaskText(ref: TaskText): Promise<TaskTextBody> {
  if (ref.kind === "task") {
    const record = await api.openTask(ref.taskId);
    const body = record.promptPath ? (await api.loadTaskFileContents(ref.taskId, record.promptPath)).body : "";
    return { title: record.name, parts: [{ heading: null, text: body }] };
  }
  const detail = await api.readOpenspecChange({ kind: "active_worktree" }, ref.change);
  const parts = detail.artifacts.flatMap((artifact) =>
    artifact.files
      .filter((f) => f.text !== null && !f.unreadable)
      .map((f) => ({ heading: f.path, text: f.text as string })),
  );
  return { title: detail.name, parts };
}

/** CRA-FR-HVEH: open the task where it is written. */
export function editTaskText(ref: TaskText): void {
  logInfo(["frontend"], "task opened for edit", { kind: ref.kind });
  if (ref.kind === "task") openTaskTab(ref.taskId);
  else openOpenSpecChange({ kind: "active_worktree" }, ref.change);
}

export function useCrText(ref: TaskText | null): { text: TaskTextBody | null; error: string | null } {
  const [text, setText] = useState<TaskTextBody | null>(null);
  const [error, setError] = useState<string | null>(null);
  const key = ref ? (ref.kind === "task" ? `d:${ref.taskId}` : `o:${ref.change}`) : "";
  // CRA-FR-ZKUH: an accepted proposal can change the text while it shows.
  const tasks = useTasksRevision();
  const revision = ref?.kind === "task" ? tasks : 0;
  // Another task starts empty. A new revision keeps the text until the
  // next one arrives.
  useEffect(() => {
    setText(null);
    setError(null);
  }, [key]);
  useEffect(() => {
    if (!ref) return;
    let live = true;
    Promise.resolve()
      .then(() => readTaskText(ref))
      .then(
        (read) => {
          if (!live) return;
          setText(read);
          setError(null);
        },
        (e: unknown) => {
          if (!live) return;
          logWarn(["frontend"], "task text read failed", { kind: ref.kind, code: factoryErrorCode(e) });
          setError("The text of the task could not be read.");
        },
      );
    return () => {
      live = false;
    };
    // The key names the task.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, revision]);
  return { text, error };
}

/** CRA-FR-QIDW: the profile choices: the project default, each vendor, each backend. */
function profileChoices(integrations: ProjectAgenticStageIntegrations | null): { value: string; label: string }[] {
  const vendors = (integrations?.choosable ?? []).map((v) => ({ value: v, label: profileWords(v, integrations) }));
  const backends = (integrations?.backends ?? []).map((b) => ({ value: b.ref, label: b.name }));
  return [...vendors, ...backends];
}

const DEFAULT_CHOICE = "";

function ProfileLine({
  item,
  role,
  integrations,
}: {
  item: FactoryItem;
  role: FactoryProfileRole;
  integrations: ProjectAgenticStageIntegrations | null;
}) {
  const [changing, setChanging] = useState(false);
  const profile = profileOf(item, role, integrations);
  const name = role === "implementation" ? "Implementation" : "Review";
  const set = async (value: string) => {
    setChanging(false);
    const next = value === DEFAULT_CHOICE ? null : value;
    try {
      await api.setFactoryItemProfile(item.itemId, role, next);
      logInfo(["frontend"], "factory item profile set", { itemId: item.itemId, role, isDefault: next === null });
      showFactoryDone(`${name} profile changed`, "The approval stays.");
    } catch (e) {
      logWarn(["frontend"], "factory item profile refused", { itemId: item.itemId, role, code: factoryErrorCode(e) });
      showFactoryRefusal(`${name} profile not changed`, e);
    }
  };
  return (
    <div className="fac-profile__line" data-testid={`cra-profile-${role}`}>
      <span className="fac-profile__role">{name}</span>
      <span className="fac-profile__value">{profile.words}</span>
      {profile.isDefault && <span className="fac-profile__default">project default</span>}
      {changing ? (
        <select
          className="input input--sm"
          aria-label={`${name} profile`}
          autoFocus
          value={item.profiles[role] ?? DEFAULT_CHOICE}
          onChange={(e) => void set(e.target.value)}
          onBlur={() => setChanging(false)}
        >
          <option value={DEFAULT_CHOICE}>Project default</option>
          {profileChoices(integrations).map((c) => (
            <option key={c.value} value={c.value}>
              {c.label}
            </option>
          ))}
        </select>
      ) : (
        <button type="button" className="btn btn--ghost btn--sm" onClick={() => setChanging(true)}>
          Change…
        </button>
      )}
    </div>
  );
}

/** CRA-FR-WIVJ / CRA-FR-KTEJ / CRA-FR-CSWJ: the profile block. */
export function ProfileBlock({
  item,
  integrations,
  areas,
  passBudget,
}: {
  item: FactoryItem;
  integrations: ProjectAgenticStageIntegrations | null;
  areas: readonly string[];
  passBudget: number | null;
}) {
  const same = sameReviewer(profileOf(item, "implementation", integrations), profileOf(item, "review", integrations));
  return (
    <section className="fac-profile" aria-label="Agents of the task" data-testid="cra-profile">
      <ProfileLine item={item} role="implementation" integrations={integrations} />
      <ProfileLine item={item} role="review" integrations={integrations} />
      {same && (
        <p className="fac-profile__warn" role="note" data-testid="cra-profile-same">
          The review uses the same vendor and model as the implementation. A second vendor finds more.
        </p>
      )}
      <div className="fac-profile__line">
        <span className="fac-profile__role">Areas</span>
        <span className="fac-profile__areas">{areas.length > 0 ? areas.join(", ") : "none named"}</span>
        <span className="fac-profile__budget">pass budget {passBudget ?? 2}</span>
      </div>
    </section>
  );
}

/**
 * CRA-FR-BMKK / CRA-FR-KRXA / CRA-FR-TQQS / CRA-FR-WOSI: the head and the
 * text. CRA-FR-DBOX: a task that is not in the plan shows the same way.
 */
export function FeatureTaskDocument({
  item,
  fallbackTitle,
  emptyActions,
}: {
  item: Pick<FactoryItem, "taskText" | "hld" | "approval">;
  fallbackTitle: string;
  /** CRA-FR-WOSI: **Choose the text…** and **Discuss with @agent** of a plan item with no text. */
  emptyActions?: ReactNode;
}) {
  const ref = item.taskText;
  const { text, error } = useCrText(ref);
  if (!ref) {
    return (
      <div className="fac-tasks__empty" data-testid="cra-no-task">
        <p className="fac-tasks__empty-line">No text yet</p>
        <p className="fac-tasks__note">Choose a task or an OpenSpec change, or ask the planning agent to write one.</p>
        {emptyActions && <div className="fac-tasks__empty-actions">{emptyActions}</div>}
      </div>
    );
  }
  return (
    <article className="fac-tasks__doc" data-testid="cra-document">
      <header className="fac-tasks__head">
        <span className="fac-tasks__path">{taskPath(ref)}</span>
        <span className="badge">{taskKind(ref)}</span>
        {item.hld.length > 0 && <span className="badge">cites {item.hld.join(", ")}</span>}
        <span className="fac-tasks__spacer" />
        <button type="button" className="btn btn--sm" onClick={() => editTaskText(ref)}>
          Edit
        </button>
      </header>
      <h2 className="fac-tasks__title">{text?.title ?? fallbackTitle}</h2>
      {item.approval === "scope_changed" && (
        <p className="fac-tasks__scope" role="note" data-testid="cra-scope-changed">
          The text changed after the approval. Approve it again.
        </p>
      )}
      <div className="fac-tasks__page doc">
        {error && <p className="fac-tasks__note">{error}</p>}
        {!error && !text && <p className="fac-tasks__note">Reading the task…</p>}
        {text?.parts.map((part, i) => (
          <section key={`${part.heading ?? ""}:${i}`}>
            {part.heading && <p className="t-eyebrow">{part.heading}</p>}
            <DocumentMarkdown text={part.text} />
          </section>
        ))}
      </div>
    </article>
  );
}
