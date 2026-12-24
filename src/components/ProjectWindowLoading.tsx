/**
 * The screen of a created project window while it mounts its project
 * (`../specifications/core/PWN-project-windows.md` PWN-FR-KQZB).
 *
 * The window is a project window from its start, so it never shows the Project
 * picker. It names the project it opens. When the mount fails, it shows the
 * failure and a control that closes the window. A project of a remote
 * environment waits for its connection, so the screen says what the connection
 * does (`../specifications/ui/RNU-remote-environments-ui.md` RNU-FR-STEP).
 */
import * as api from "../api";
import { useEnvironment } from "../state/environments";
import { lostText, sentenceOf, STEP_TEXT } from "./environments/environmentText";

interface ProjectWindowLoadingProps {
  name: string;
  /** The failure of the mount; empty while the mount runs. */
  error: string;
  /** The remote environment of the project, or `null` for this computer. */
  environment?: string | null;
  onClose: () => void;
  onRetry: () => void;
}

export function ProjectWindowLoading({
  name,
  error,
  environment = null,
  onClose,
  onRetry,
}: ProjectWindowLoadingProps) {
  const label = name || "the project";
  return (
    <div className="project-window-loading" aria-busy={error ? undefined : true}>
      <p className="project-window-loading__title" role="status">
        {error ? `Could not open ${label}` : `Opening ${label}…`}
      </p>
      {!error && environment && <EnvironmentWait environment={environment} />}
      {error && (
        <>
          <p className="project-window-loading__error" role="alert">
            {environment ? sentenceOf(error) : error}
          </p>
          {environment && <EnvironmentRetry environment={environment} onRetry={onRetry} />}
          <button type="button" className="btn btn--sm" onClick={onClose}>
            Close this tab
          </button>
        </>
      )}
    </div>
  );
}

/** RNU-FR-LOST: a host whose key changed opens after the author trusts the new one. */
function EnvironmentRetry({ environment: id, onRetry }: { environment: string; onRetry: () => void }) {
  const environment = useEnvironment(id);
  const fingerprint = environment?.failure?.fingerprint;
  if (!environment || !fingerprint) {
    return (
      <button type="button" className="btn btn--default btn--sm" onClick={onRetry}>
        Try again
      </button>
    );
  }
  return (
    <>
      <p className="env-note">{lostText(environment, Date.now())}</p>
      <button
        type="button"
        className="btn btn--default btn--sm"
        onClick={() =>
          void api
            .connectEnvironment({ environment: id, confirmedKey: fingerprint })
            .catch(() => {})
            .then(onRetry)
        }
      >
        Trust the new key
      </button>
    </>
  );
}

function EnvironmentWait({ environment: id }: { environment: string }) {
  const environment = useEnvironment(id);
  if (!environment || environment.state === "connected") return null;
  return (
    <>
      <p className="env-note">
        {environment.failure
          ? lostText(environment, Date.now())
          : `${STEP_TEXT[environment.step ?? "connect"]}: ${environment.name}`}
      </p>
      <div className="env-actions">
        {environment.failure && (
          <button
            type="button"
            className="btn btn--sm"
            onClick={() => void api.retryEnvironment(id).catch(() => {})}
          >
            Try now
          </button>
        )}
        <button
          type="button"
          className="btn btn--ghost btn--sm"
          onClick={() => void api.disconnectEnvironment(id).catch(() => {})}
        >
          Cancel
        </button>
      </div>
    </>
  );
}
