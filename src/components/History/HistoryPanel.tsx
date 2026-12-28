/**
 * The version list of the bottom panel (`HVW-history-viewer.md` HVW-FR-01 to
 * HVW-FR-02): the commits that changed the artifact of the active tab.
 */
import type { EntityVersion, HistoryEntity, HistoryVersionTarget } from "../../types";
import { moveRowFocus } from "../Git/GitLog";
import { useVersions } from "./useVersions";

export interface HistoryPanelProps {
  entity: HistoryEntity | null;
  onOpenVersion?: (target: HistoryVersionTarget) => void;
}

export function HistoryPanel({ entity, onOpenVersion }: HistoryPanelProps) {
  return (
    <div className="history" data-testid="history-panel">
      {/* SNV-FR-57: the label is an eyebrow. The file name keeps its own case. */}
      <div className="t-eyebrow history__head">
        HISTORY
        {entity && (
          <>
            {" — "}
            <span className="t-eyebrow__literal">{entity.name}</span>
          </>
        )}
      </div>
      {entity === null ? (
        <p className="history__note">Open a file to see its versions.</p>
      ) : entity.inStream ? (
        <p className="history__note">
          This tab shows the copy of a work stream. History shows the versions on the active branch.
        </p>
      ) : (
        <Versions key={entity.id} entity={entity} onOpenVersion={onOpenVersion} />
      )}
    </div>
  );
}

/** The local date and time of a version, to the minute. */
const instantOf = (version: EntityVersion) =>
  new Date(version.timestamp * 1000).toLocaleString(undefined, {
    dateStyle: "medium",
    timeStyle: "short",
  });

function Versions({ entity, onOpenVersion }: HistoryPanelProps & { entity: HistoryEntity }) {
  const { list, error, reload } = useVersions(entity.id);
  if (error !== null)
    return (
      <div className="history__note" role="alert">
        <p>{error}</p>
        <button type="button" className="btn btn--default btn--sm" onClick={reload}>
          Try again
        </button>
      </div>
    );
  if (list === null) return <p className="history__note">Reading the history…</p>;
  if (list.versions.length === 0)
    return (
      <p className="history__note">No version yet. No commit of this branch holds the file.</p>
    );
  const open = (version: EntityVersion) =>
    onOpenVersion?.({
      entityId: entity.id,
      name: entity.name,
      hash: version.hash,
      shortHash: version.shortHash,
    });
  return (
    <>
      <ul
        className="history__list"
        aria-label={`Versions of ${entity.name}`}
        onKeyDown={(e) => moveRowFocus(e, "button")}
      >
        {list.versions.map((version) => (
          <li key={version.hash}>
            <button
              type="button"
              className="history__row"
              aria-current={version.hash === entity.shownHash || undefined}
              onClick={() => open(version)}
            >
              <span className="t-hash">{version.shortHash}</span>
              <span className="history__message" title={version.commitMessage}>
                {version.commitMessage}
              </span>
              {version.status === "deleted" ? (
                <span className="t-meta history__path">deleted the file</span>
              ) : (
                version.path !== entity.id && (
                  <span className="t-meta history__path" title={version.path}>
                    {version.path}
                  </span>
                )
              )}
              <span className="t-meta history__who">
                {version.author} · {instantOf(version)}
              </span>
            </button>
          </li>
        ))}
      </ul>
      {list.truncated && (
        <p className="history__note">
          {`This list shows the newest ${list.versions.length} ${
            list.versions.length === 1 ? "version" : "versions"
          }. Older versions are not shown.`}
        </p>
      )}
      {list.unread && (
        <p className="history__note">
          Synthesis read only the newest commits of this branch. Older versions can exist.
        </p>
      )}
    </>
  );
}
