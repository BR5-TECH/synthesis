/**
 * The History detail tab (`HVW-history-viewer.md` HVW-FR-02 to HVW-FR-06,
 * HVW-FR-10): one version of one artifact, read-only, beside another version or
 * the current file.
 */
import { useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";

import * as api from "../../api";
import { coalescedRun } from "../../coalescedRun";
import { hunksBetween } from "../../diff/localHunks";
import { onChangesUpdated } from "../../events";
import { useDiscussionControl } from "../../hooks/useDiscussionControl";
import { useProjectArtifacts } from "../../hooks/useProjectArtifacts";
import { logWarn } from "../../logging";
import { hydrateDiffModes, useDiffModes } from "../../state/diffModes";
import type { EditSessionStore } from "../../state/editSessions";
import type { FlowSessionStore } from "../../state/flowSessions";
import type {
  DiscussionTarget,
  HistoryVersionTarget,
  OpenableArtifact,
  RestoredVersion,
  VersionDetail,
} from "../../types";
import { ActionControl } from "../ActionControl";
import { DiffComparisonBody, DiffModeToolbar, isMarkdownPath } from "../DiffView";
import { FlowAtVersion } from "./FlowAtVersion";
import { RestoreConfirm } from "./RestoreConfirm";
import { useVersions } from "./useVersions";
import { historyErrorText, restoreBlock } from "./words";

/** HVW-FR-HCRA: what the shell answers to a restore. Null when the author stopped it. */
export type RestoreVersion = (target: HistoryVersionTarget) => Promise<RestoredVersion | null>;

export interface VersionViewProps {
  target: HistoryVersionTarget;
  sessions: EditSessionStore;
  flows: FlowSessionStore;
  onRestore: RestoreVersion;
  onOpenArtifact?: (item: OpenableArtifact) => void;
  onOpenDraftById?: (draftId: string) => void;
  /** SNV-FR-56: the confirmation opens, so each other overlay closes. */
  onOverlayOpening?: () => void;
}

export function VersionView({
  target,
  sessions,
  flows,
  onRestore,
  onOpenArtifact,
  onOpenDraftById,
  onOverlayOpening,
}: VersionViewProps) {
  const { entityId, hash } = target;
  const modes = useDiffModes();
  useEffect(() => void hydrateDiffModes(), []);
  const { list, error: listError } = useVersions(entityId);
  const [compareTo, setCompareTo] = useState("previous");
  const [view, setView] = useState<"plan" | "comparison">("plan");
  const { detail, comparedTo, error } = useVersionDetail(entityId, hash, compareTo);

  const discussionTarget = useMemo<DiscussionTarget>(
    () => ({ kind: "artifact", artifactId: entityId }),
    [entityId],
  );
  const control = useDiscussionControl(discussionTarget);
  const project = useProjectArtifacts();
  const missing = project.loaded && !project.artifacts.some((a) => a.id === entityId);

  useSyncExternalStore(sessions.subscribe, sessions.getVersion);
  useSyncExternalStore(flows.subscribe, flows.getVersion);
  const unsaved = !!sessions.get(entityId)?.dirty || !!flows.get(entityId)?.dirty;

  const isFlow = detail?.kind === "flow";
  const showsPlan = isFlow && view === "plan";
  const isBinary = detail?.revisions.isBinary ?? false;
  const richApplies = (isMarkdownPath(entityId) || isFlow) && !isBinary;
  const rendering = richApplies && modes.rendering === "rich" ? "rich" : "source";
  const payload = useMemo(() => {
    if (detail === null) return null;
    const { old, new: now, isBinary } = detail.revisions;
    return isBinary ? { hunks: [], isBinary: true } : hunksBetween(old, now);
  }, [detail]);

  return (
    <div className="diff-view history-view" data-testid="history-view">
      <div className="panel-header">
        <span className="panel-header__title panel-header__title--file">{target.name}</span>
        <span className="diff-view__path">{detail?.version.path ?? entityId}</span>
        {detail && (
          <span className="diff-view__comparison">
            {`${detail.version.shortHash} · ${detail.version.commitMessage} · ${detail.version.author}`}
          </span>
        )}
      </div>
      <div className="history-view__bar">
        {isFlow && (
          <div className="history-view__views" role="radiogroup" aria-label="View">
            {(["plan", "comparison"] as const).map((option) => (
              <button
                key={option}
                type="button"
                role="radio"
                aria-checked={view === option}
                className="btn btn--sm btn--ghost"
                data-active={view === option}
                onClick={() => setView(option)}
              >
                {option === "plan" ? "Plan" : "Comparison"}
              </button>
            ))}
          </div>
        )}
        {!showsPlan && (
          <>
            <label className="history-view__compare">
              Compare with
              <select className="select" value={compareTo} onChange={(e) => setCompareTo(e.target.value)}>
                <option value="previous">Previous version</option>
                <option value="current">Current file</option>
                {(list?.versions ?? [])
                  .filter((version) => version.hash !== hash)
                  .map((version) => (
                    <option key={version.hash} value={version.hash}>
                      {`${version.shortHash} ${version.commitMessage}`}
                    </option>
                  ))}
              </select>
            </label>
            {detail && <span className="t-meta">{sidesOf(detail, comparedTo)}</span>}
          </>
        )}
        {detail && (
          <Restore
            target={target}
            path={entityId}
            branch={list?.branch ?? ""}
            // Until the list is there, nothing says which branch gets the commit.
            block={list === null ? (listError ?? "Reading the history…") : restoreBlock(detail.version, list, unsaved)}
            onRestore={onRestore}
            onOverlayOpening={onOverlayOpening}
          />
        )}
      </div>
      {showsPlan ? (
        detail.body === undefined ? (
          <div className="changes-state" data-state="deleted">
            This version deleted the file.
          </div>
        ) : (
          <FlowAtVersion
            flowId={entityId}
            body={detail.body}
            references={detail.references ?? []}
            onOpenArtifact={onOpenArtifact}
            onOpenDraftById={onOpenDraftById}
          />
        )
      ) : (
        <>
          <DiffModeToolbar
            visualization={modes.visualization}
            rendering={rendering}
            richApplies={richApplies}
          />
          <div className="diff-view__body editor-zoom" data-zoom-scroller="" data-page="off">
            <DiffComparisonBody
              payload={payload}
              revisions={detail?.revisions ?? null}
              visualization={modes.visualization}
              rendering={rendering}
              flow={isFlow}
              isBinary={isBinary}
              error={error}
              awaiting={detail === null && error === null}
              emptyLabel="The two versions have the same content."
              fileName={entityId}
            />
          </div>
        </>
      )}
      {/* HVW-FR-10: bound to the artifact as it is now, not to the version. */}
      <div className={showsPlan ? "flow-actionhost" : undefined}>
        <ActionControl discussions={control.discussions} readOnly itemNoun="file" missing={missing} />
      </div>
    </div>
  );
}

/** HVW-FR-DYOR: the two sides in the order the comparison shows them. */
function sidesOf(detail: VersionDetail, comparedTo: string): string {
  const own = detail.version.shortHash;
  if (comparedTo === "current") return `${own} → current file`;
  if (!detail.other)
    return detail.revisions.old === null && !detail.revisions.isBinary
      ? `no earlier version → ${own}`
      : `earlier version → ${own}`;
  const other = detail.other.shortHash;
  return detail.otherIsNewer ? `${own} → ${other}` : `${other} → ${own}`;
}

/** `comparedTo` is the selection that `detail` answers, for the names of its sides. */
interface DetailRead {
  detail: VersionDetail | null;
  comparedTo: string;
  error: string | null;
}

function useVersionDetail(entityId: string, hash: string, compareTo: string) {
  const [read, setRead] = useState<DetailRead>({ detail: null, comparedTo: compareTo, error: null });
  const ticket = useRef(0);
  const load = useCallback(async () => {
    const mine = ++ticket.current;
    try {
      const detail = await api.loadVersionDetail(entityId, hash, compareTo);
      if (mine === ticket.current) setRead({ detail, comparedTo: compareTo, error: null });
    } catch (e) {
      logWarn(["frontend"], "version not read", { rule: "HVW-FR-04" });
      if (mine === ticket.current)
        setRead({ detail: null, comparedTo: compareTo, error: historyErrorText(e) });
    }
  }, [entityId, hash, compareTo]);
  useEffect(() => void load(), [load]);
  // A version never changes. The current file does, and a branch that is checked
  // out now can hold a version that was not there.
  const follows = compareTo === "current" || read.error !== null;
  useEffect(() => {
    if (!follows) return;
    const runner = coalescedRun(load);
    let unlisten: (() => void) | undefined;
    let gone = false;
    void onChangesUpdated(() => runner.run()).then((fn) => {
      if (gone) fn();
      else unlisten = fn;
    });
    return () => {
      gone = true;
      runner.dispose();
      unlisten?.();
    };
  }, [load, follows]);
  return read;
}

/** HVW-FR-06 to HVW-FR-HCRA: the action, its confirmation, and its result. */
function Restore({
  target,
  path,
  branch,
  block,
  onRestore,
  onOverlayOpening,
}: {
  target: HistoryVersionTarget;
  path: string;
  branch: string;
  block: string | null;
  onRestore: RestoreVersion;
  onOverlayOpening?: () => void;
}) {
  const [asking, setAsking] = useState(false);
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<{ ok: boolean; text: string } | null>(null);
  const openerRef = useRef<HTMLButtonElement>(null);

  const settle = async (confirmed: boolean) => {
    setAsking(false);
    openerRef.current?.focus();
    if (!confirmed) return;
    setBusy(true);
    setResult(null);
    try {
      const made = await onRestore(target);
      if (made) setResult({ ok: true, text: `Restored in commit ${made.shortId}.` });
    } catch (e) {
      setResult({ ok: false, text: historyErrorText(e) });
    } finally {
      setBusy(false);
    }
  };
  const disabled = block !== null || busy;
  return (
    <div className="history-view__restore">
      {result && (
        <span className="t-meta" role={result.ok ? "status" : "alert"} data-ok={result.ok}>
          {result.text}
        </span>
      )}
      {block !== null && (
        <span className="t-meta" id="history-restore-block">
          {block}
        </span>
      )}
      <button
        type="button"
        className="btn btn--sm btn--default"
        ref={openerRef}
        aria-disabled={disabled || undefined}
        aria-describedby={block !== null ? "history-restore-block" : undefined}
        onClick={() => {
          if (disabled) return;
          onOverlayOpening?.();
          setAsking(true);
        }}
      >
        Restore this version…
      </button>
      {asking && (
        <RestoreConfirm
          path={path}
          version={target.shortHash}
          branch={branch}
          onSettle={(confirmed) => void settle(confirmed)}
        />
      )}
    </div>
  );
}
