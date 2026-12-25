/**
 * The document column of the change request tab (`CRA-change-request-approval.md`
 * CRA-FR-BMKK through CRA-FR-QIDW, CRA-FR-TQQS, CRA-FR-WOSI): the place, the
 * kind, the citations, and the title of the selected change request, its text
 * read-only on the page, and the profile block of the agents that implement
 * and review it.
 */
import { useEffect, useState, type ReactNode } from "react";

import * as api from "../../../api";
import { logInfo, logWarn } from "../../../logging";
import { openDraftTab } from "../../../state/decompositionRoutes";
import { factoryErrorCode } from "../../../state/factoryErrors";
import { showFactoryDone, showFactoryRefusal } from "../../../state/factoryToasts";
import { openOpenSpecChange } from "../../../state/openspec/changeRoutes";
import type {
  ChangeRequestRef,
  FactoryItem,
  FactoryProfileRole,
  ProjectAgenticStageIntegrations,
} from "../../../types";
import { DocumentMarkdown } from "../../DocumentViewer/DocumentMarkdown";
import { crKind, crPath } from "./craModel";
import { profileOf, profileWords, sameReviewer } from "./tabModel";
import { useDraftsRevision } from "./useDraftsRevision";

/** The text of a change request, as read for the document column. */
export interface CrText {
  title: string;
  /** Markdown parts, each with its heading where it has one. */
  parts: { heading: string | null; text: string }[];
}

/** CRA-FR-KRXA: read the text of a change request. */
export async function readChangeRequest(ref: ChangeRequestRef): Promise<CrText> {
  if (ref.kind === "draft") {
    const record = await api.openDraft(ref.draftId);
    const body = record.promptPath ? (await api.loadDraftFileContents(ref.draftId, record.promptPath)).body : "";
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

/** CRA-FR-HVEH: open the change request where it is written. */
export function editChangeRequest(ref: ChangeRequestRef): void {
  logInfo(["frontend"], "change request opened for edit", { kind: ref.kind });
  if (ref.kind === "draft") openDraftTab(ref.draftId);
  else openOpenSpecChange({ kind: "active_worktree" }, ref.change);
}

export function useCrText(ref: ChangeRequestRef | null): { text: CrText | null; error: string | null } {
  const [text, setText] = useState<CrText | null>(null);
  const [error, setError] = useState<string | null>(null);
  const key = ref ? (ref.kind === "draft" ? `d:${ref.draftId}` : `o:${ref.change}`) : "";
  // CRA-FR-ZKUH: an accepted proposal can change the text while it shows.
  const drafts = useDraftsRevision();
  const revision = ref?.kind === "draft" ? drafts : 0;
  // Another change request starts empty. A new revision keeps the text until the
  // next one arrives.
  useEffect(() => {
    setText(null);
    setError(null);
  }, [key]);
  useEffect(() => {
    if (!ref) return;
    let live = true;
    Promise.resolve()
      .then(() => readChangeRequest(ref))
      .then(
        (read) => {
          if (!live) return;
          setText(read);
          setError(null);
        },
        (e: unknown) => {
          if (!live) return;
          logWarn(["frontend"], "change request text read failed", { kind: ref.kind, code: factoryErrorCode(e) });
          setError("The text of the change request could not be read.");
        },
      );
    return () => {
      live = false;
    };
    // The key names the change request.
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
    <section className="fac-profile" aria-label="Agents of the change request" data-testid="cra-profile">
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
 * text. CRA-FR-DBOX: an unpublished change request shows the same way.
 */
export function CrDocument({
  item,
  fallbackTitle,
  emptyActions,
}: {
  item: Pick<FactoryItem, "changeRequest" | "hld" | "approval">;
  fallbackTitle: string;
  /** CRA-FR-WOSI: **Link change request…** and **Discuss with @agent** of a task with no change request. */
  emptyActions?: ReactNode;
}) {
  const ref = item.changeRequest;
  const { text, error } = useCrText(ref);
  if (!ref) {
    return (
      <div className="fac-cr__empty" data-testid="cra-no-change-request">
        <p className="fac-cr__empty-line">No change request yet</p>
        <p className="fac-cr__note">Link a draft or an OpenSpec change, or ask the planning agent to write one.</p>
        {emptyActions && <div className="fac-cr__empty-actions">{emptyActions}</div>}
      </div>
    );
  }
  return (
    <article className="fac-cr__doc" data-testid="cra-document">
      <header className="fac-cr__head">
        <span className="fac-cr__path">{crPath(ref)}</span>
        <span className="badge">{crKind(ref)}</span>
        {item.hld.length > 0 && <span className="badge">cites {item.hld.join(", ")}</span>}
        <span className="fac-cr__spacer" />
        <button type="button" className="btn btn--sm" onClick={() => editChangeRequest(ref)}>
          Edit
        </button>
      </header>
      <h2 className="fac-cr__title">{text?.title ?? fallbackTitle}</h2>
      {item.approval === "scope_changed" && (
        <p className="fac-cr__scope" role="note" data-testid="cra-scope-changed">
          The text changed after the approval. Approve it again.
        </p>
      )}
      <div className="fac-cr__page doc">
        {error && <p className="fac-cr__note">{error}</p>}
        {!error && !text && <p className="fac-cr__note">Reading the change request…</p>}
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
