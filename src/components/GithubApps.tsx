import { useEffect, useRef, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import * as api from "../api";
import { logWarn } from "../logging";
import { FocusTrapDialog } from "./FocusTrapDialog";
import { tokenErrorMessage } from "./GithubTokens";
import { Icon } from "./icons";
import { LoadFailureLine } from "./LoadFailureLine";
import { TextEntryDialog } from "./TextEntryDialog";
import {
  DEFAULT_GITHUB_HOST,
  GITHUB_APP_ERRORS,
  GITHUB_TOKEN_ERRORS,
  githubHostOf,
  type GithubAppRecord,
} from "../types";

/**
 * The GitHub Apps that runs and agents use for pull requests —
 * `specifications/ui/GHA-github-authentication.md` (GHA-FR-JGNE to
 * GHA-FR-YBZV). Its backend is
 * `specifications/core/GAC-github-app-credential.md`.
 *
 * The private key is in the state of the dialog alone, and only until its
 * submission ends (GHA-FR-MRGG).
 */

/** GHA-FR-XHSD: a larger file is no private key and is not read. */
const MAX_KEY_FILE_BYTES = 64 * 1024;

/** The words of GitHub's permission page. */
const PERMISSION_NAMES: Record<string, string> = {
  pull_requests: "Pull requests",
  issues: "Issues",
  contents: "Contents",
  checks: "Checks",
  statuses: "Commit statuses",
};

/** GHA-FR-KMMK: what the App needs. The backend checks the same list. */
export const NEEDED_APP_PERMISSIONS = [
  "pull_requests:write",
  "issues:write",
  "contents:write",
  "checks:read",
  "statuses:read",
];

function permissionText(permission: string): string {
  const [name, level] = permission.split(":");
  return `${PERMISSION_NAMES[name] ?? name}: ${level}`;
}

/** GHA-FR-TUGA: a typed error as text that says what to do about it. */
export function appErrorMessage(e: unknown): string {
  const raw = typeof e === "string" ? e : e instanceof Error ? e.message : "";
  switch (raw) {
    case GITHUB_APP_ERRORS.keyInvalid:
      return "That is not a private key Synthesis can use. Give the whole .pem file that GitHub made for the App.";
    case GITHUB_APP_ERRORS.idInvalid:
      return "The App ID is a number. GitHub shows it at the top of the App's settings page.";
    case GITHUB_APP_ERRORS.duplicateApp:
      return "That App is already in the list. Remove it first to give it a new key.";
    case GITHUB_APP_ERRORS.rejected:
      return "GitHub refused the App. Check that the App ID and the key belong together, that the key still exists on GitHub, and that this computer's clock is correct.";
    case GITHUB_APP_ERRORS.suspended:
      return "The App is suspended. Activate it again on GitHub.";
    case GITHUB_APP_ERRORS.unknownApp:
      return "That App is no longer in the list.";
    case GITHUB_TOKEN_ERRORS.duplicateLabel:
      return "Another App already uses that name. Pick a different one.";
    case GITHUB_TOKEN_ERRORS.githubUnreachable:
      return "Could not reach GitHub, so nothing changed. Try again when you are online.";
    case GITHUB_TOKEN_ERRORS.keychainUnavailable:
      return "The system keychain is unavailable, so the App's key could not be read or stored.";
    default:
      return tokenErrorMessage(e);
  }
}

function logAppFailure(message: string, e: unknown, fields: Record<string, unknown> = {}) {
  logWarn(["frontend", "remote"], message, { ...fields, error: appErrorMessage(e) });
}

/** One thing that stops agents, and the page of GitHub that solves it. */
interface AppProblem {
  text: string;
  action: string;
  url: string;
}

/** GHA-FR-SXSW: what stops agents from full use of the App. */
export function appProblems(app: GithubAppRecord): AppProblem[] {
  const list = (permissions: string[]) => permissions.map(permissionText).join(", ");
  const problems: AppProblem[] = [];
  if (app.missingPermissions.length > 0) {
    problems.push({
      text: `The App does not have: ${list(app.missingPermissions)}.`,
      action: "Change permissions",
      url: app.permissionsUrl,
    });
  }
  if (app.installations.length === 0) {
    problems.push({
      text: "The App is not installed on an account, so runs and agents act as you.",
      action: "Install",
      url: app.installUrl,
    });
  }
  for (const installation of app.installations) {
    // What the App itself lacks is said once, above.
    const waiting = installation.missingPermissions.filter(
      (permission) => !app.missingPermissions.includes(permission),
    );
    if (installation.suspended) {
      problems.push({
        text: `The installation on ${installation.account} is suspended.`,
        action: "Open installation",
        url: installation.url,
      });
    } else if (waiting.length > 0) {
      problems.push({
        text: `${installation.account} has not accepted: ${list(waiting)}.`,
        action: "Review request",
        url: installation.url,
      });
    }
  }
  return problems;
}

function AppProblems({ app }: { app: GithubAppRecord }) {
  return (
    <div className="github-apps__problems" data-testid="github-app-problems">
      {appProblems(app).map((problem) => (
        <div key={problem.text} className="t-ui-sm">
          ⚠ {problem.text}{" "}
          <button
            className="btn btn--ghost btn--sm"
            onClick={() => {
              void openUrl(problem.url).catch((e: unknown) =>
                logAppFailure("github app page could not open", e, { appRecordId: app.id }),
              );
            }}
          >
            {problem.action}
          </button>
        </div>
      ))}
    </div>
  );
}

interface AddAppDialogProps {
  onClose: () => void;
  /** Resolves with the stored App; rejects with a typed backend error. */
  onAdd: (
    label: string,
    appId: string,
    privateKey: string,
    host: string,
  ) => Promise<GithubAppRecord>;
  /** Reads the App from GitHub again. */
  onCheck: (id: string) => Promise<GithubAppRecord>;
}

/** GHA-FR-KMMK: the Add GitHub App dialog. */
export function AddAppDialog({ onClose, onAdd, onCheck }: AddAppDialogProps) {
  /** The stored App, while it has a problem. */
  const [added, setAdded] = useState<GithubAppRecord | null>(null);
  const [host, setHost] = useState("");
  const [appId, setAppId] = useState("");
  const [privateKey, setPrivateKey] = useState("");
  const [label, setLabel] = useState("");
  const [error, setError] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const fileInput = useRef<HTMLInputElement>(null);
  const keyField = useRef<HTMLTextAreaElement>(null);
  const checkButton = useRef<HTMLButtonElement>(null);

  // The form and its focus are gone when the problems show.
  const hasProblems = added !== null;
  useEffect(() => {
    if (hasProblems) checkButton.current?.focus();
  }, [hasProblems]);

  const canAdd = appId.trim() !== "" && privateKey.trim() !== "" && !submitting;

  const submit = async () => {
    if (!canAdd) return;
    setSubmitting(true);
    setError("");
    try {
      const app = await onAdd(label.trim(), appId.trim(), privateKey, host);
      setPrivateKey("");
      if (appProblems(app).length === 0) onClose();
      else {
        setAdded(app);
        setSubmitting(false);
      }
    } catch (e) {
      logAppFailure("github app add refused", e);
      setError(appErrorMessage(e));
      // GHA-FR-MRGG: the key goes, and the other fields stay.
      setPrivateKey("");
      setSubmitting(false);
      // The Add control that had focus is disabled now, and the key is the
      // field to fill again.
      keyField.current?.focus();
    }
  };

  const check = async () => {
    if (added === null || submitting) return;
    setSubmitting(true);
    setError("");
    try {
      const app = await onCheck(added.id);
      if (appProblems(app).length === 0) onClose();
      else setAdded(app);
    } catch (e) {
      logAppFailure("github app check failed", e, { appRecordId: added.id });
      setError(appErrorMessage(e));
    } finally {
      setSubmitting(false);
    }
  };

  const readFile = async (file: File | undefined) => {
    if (!file) return;
    setError("");
    if (file.size > MAX_KEY_FILE_BYTES) {
      setError("That file is too large to be a private key. Choose the .pem file from GitHub.");
      return;
    }
    try {
      setPrivateKey(await file.text());
    } catch {
      logWarn(["frontend"], "github app key file could not be read");
      setError("That file could not be read.");
    }
  };

  return (
    <div
      className="scrim"
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <FocusTrapDialog
        className="modal github-app-dialog"
        aria-labelledby="add-app-title"
        onClose={onClose}
        initialFocus={() => document.getElementById("gh-app-id")}
      >
        <div className="modal__head">
          <Icon.Plus size={14} />
          <div className="modal__title" id="add-app-title">
            {added === null ? "Add GitHub App" : `${added.label} is not ready yet`}
          </div>
          <button className="btn btn--ghost btn--icon btn--sm" aria-label="Close" onClick={onClose}>
            <Icon.X size={12} />
          </button>
        </div>
        {added !== null && (
          <div className="modal__body">
            <p className="t-p">
              Synthesis stored the App, but runs and agents cannot do all their work with it. Solve this on
              GitHub, then check again.
            </p>
            <AppProblems app={added} />
          </div>
        )}
        {added === null && (
          <div className="modal__body">
            <div className="picker-field">
              <label className="picker-field__label" htmlFor="gh-app-host">
                Domain
              </label>
              <input
                id="gh-app-host"
                className="input input--mono"
                autoComplete="off"
                autoCapitalize="off"
                spellCheck={false}
                placeholder={DEFAULT_GITHUB_HOST}
                value={host}
                onChange={(e) => setHost(e.target.value)}
              />
            </div>
  
            <div className="picker-field">
              <label className="picker-field__label" htmlFor="gh-app-id">
                App ID
              </label>
              <input
                id="gh-app-id"
                className="input input--mono"
                inputMode="numeric"
                autoComplete="off"
                spellCheck={false}
                placeholder="123456"
                value={appId}
                onChange={(e) => setAppId(e.target.value)}
              />
            </div>
  
            <div className="picker-field">
              <label className="picker-field__label" htmlFor="gh-app-key">
                Private key
              </label>
              <textarea
                ref={keyField}
                id="gh-app-key"
                className="textarea input--mono github-app__key"
                rows={3}
                autoComplete="off"
                autoCapitalize="off"
                autoCorrect="off"
                spellCheck={false}
                placeholder="Paste the key, or choose its .pem file"
                value={privateKey}
                onChange={(e) => setPrivateKey(e.target.value)}
              />
              <button
                className="btn btn--default btn--sm"
                style={{ alignSelf: "flex-start" }}
                onClick={() => fileInput.current?.click()}
              >
                Choose .pem file
              </button>
              <input
                ref={fileInput}
                type="file"
                accept=".pem"
                hidden
                data-testid="gh-app-key-file"
                onChange={(e) => {
                  const file = e.target.files?.[0];
                  // The same file can be chosen again after a refusal.
                  e.target.value = "";
                  void readFile(file);
                }}
              />
            </div>
  
            <div className="picker-field">
              <label className="picker-field__label" htmlFor="gh-app-label">
                Label (optional)
              </label>
              <input
                id="gh-app-label"
                className="input"
                placeholder="Defaults to the App's name"
                value={label}
                onChange={(e) => setLabel(e.target.value)}
              />
            </div>
  
            <div className="t-ui-sm t-muted" data-testid="gh-app-permissions">
              Install the App on your repositories, and give it these repository permissions:
              <ul className="github-app__permissions">
                {NEEDED_APP_PERMISSIONS.map((permission) => (
                  <li key={permission}>{permissionText(permission)}</li>
                ))}
              </ul>
            </div>
          </div>
        )}
        {error && (
          <div className="github-app-dialog__error">
            <span className="picker-error" role="alert" data-testid="add-app-error">
              ✗ {error}
            </span>
          </div>
        )}
        <div className="modal__actions">
          <button className="btn btn--ghost" onClick={onClose}>
            {added === null ? "Cancel" : "Done"}
          </button>
          {added === null ? (
            <button className="btn btn--primary" disabled={!canAdd} onClick={() => void submit()}>
              Add
            </button>
          ) : (
            // Not `disabled`: that would drop the focus of the keyboard user.
            <button
              ref={checkButton}
              className="btn btn--primary"
              aria-disabled={submitting}
              onClick={() => void check()}
            >
              {submitting ? "Checking…" : "Check again"}
            </button>
          )}
        </div>
      </FocusTrapDialog>
    </div>
  );
}

function AppRow({
  app,
  busy,
  onVerify,
  onRename,
  onRemove,
}: {
  app: GithubAppRecord;
  busy: boolean;
  onVerify: () => void;
  onRename: () => void;
  onRemove: () => void;
}) {
  const host = githubHostOf(app);
  return (
    <div
      className="card"
      data-testid="github-app-row"
      style={{
        display: "flex",
        alignItems: "center",
        justifyContent: "space-between",
        flexWrap: "wrap",
        gap: 12,
        padding: "10px 14px",
      }}
    >
      <div className="github-apps__text" style={{ flex: "1 1 260px", minWidth: 0 }}>
        <div style={{ fontSize: "var(--fs-ui-md)", fontWeight: 600, color: "var(--fg-1)" }}>
          {app.label}
          <span
            className={app.state === "valid" ? "badge badge--ok" : "badge badge--warn"}
            style={{ marginLeft: 6 }}
          >
            {app.state}
          </span>
        </div>
        <div className="t-ui-sm t-muted">
          {app.slug}[bot] · App {app.appId}
        </div>
        {host !== DEFAULT_GITHUB_HOST && <div className="t-ui-sm t-muted">{host}</div>}
        {appProblems(app).length > 0 && <AppProblems app={app} />}
      </div>
      <div style={{ display: "flex", alignItems: "center", gap: 8, marginLeft: "auto" }}>
        <span className="t-meta" style={{ whiteSpace: "nowrap" }}>
          added {app.addedAt.slice(0, 10)}
        </span>
        <button
          className="btn btn--ghost btn--sm"
          aria-label={`Verify ${app.label}`}
          // Not `disabled`: that would drop the focus of the keyboard user.
          aria-disabled={busy}
          onClick={() => {
            if (!busy) onVerify();
          }}
        >
          Verify
        </button>
        <button
          className="btn btn--ghost btn--sm"
          aria-label={`Rename ${app.label}`}
          disabled={busy}
          onClick={onRename}
        >
          Rename
        </button>
        <button
          className="btn btn--danger btn--sm"
          aria-label={`Remove ${app.label}`}
          disabled={busy}
          onClick={onRemove}
        >
          Remove
        </button>
      </div>
    </div>
  );
}

/** GHA-FR-JGNE: the list, below the tokens. */
export function GithubApps() {
  const [apps, setApps] = useState<GithubAppRecord[] | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [error, setError] = useState("");
  const [adding, setAdding] = useState(false);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [renaming, setRenaming] = useState<GithubAppRecord | null>(null);
  const [removing, setRemoving] = useState<GithubAppRecord | null>(null);

  const load = () =>
    api
      .listGithubApps()
      .then((list) => {
        setApps(Array.isArray(list) ? list : []);
        setLoadError(null);
      })
      .catch((e) => {
        logAppFailure("github app list could not be read", e);
        setApps(null);
        setLoadError(appErrorMessage(e));
      });

  useEffect(() => {
    void load();
  }, []);

  const replace = (updated: GithubAppRecord) =>
    setApps((prev) => (prev ?? []).map((a) => (a.id === updated.id ? updated : a)));

  const onVerify = async (id: string) => {
    setBusyId(id);
    setError("");
    try {
      replace(await api.verifyGithubApp(id));
    } catch (e) {
      logAppFailure("github app verify failed", e, { appRecordId: id });
      setError(appErrorMessage(e));
    } finally {
      setBusyId(null);
    }
  };

  // A refusal goes back to the dialog, which stays open with the typed label.
  const onRename = async (app: GithubAppRecord, next: string) => {
    setError("");
    try {
      replace(await api.renameGithubApp(app.id, next));
      setRenaming(null);
    } catch (e) {
      logAppFailure("github app rename refused", e, { appRecordId: app.id });
      throw appErrorMessage(e);
    }
  };

  const onRemove = async (id: string) => {
    setBusyId(id);
    setError("");
    try {
      await api.removeGithubApp(id);
      setApps((prev) => (prev ?? []).filter((a) => a.id !== id));
    } catch (e) {
      logAppFailure("github app removal failed", e, { appRecordId: id });
      setError(appErrorMessage(e));
    } finally {
      setBusyId(null);
      setRemoving(null);
    }
  };

  return (
    <section data-testid="github-apps" aria-labelledby="github-apps-title">
      <h3 className="t-h3" id="github-apps-title">
        GitHub Apps for runs and agents
      </h3>
      <p className="t-p" style={{ marginBottom: 12 }}>
        Runs and agents open pull requests under the name of the App. All other work with GitHub uses your tokens.
      </p>

      {apps === null && loadError === null && <div className="t-muted">Loading…</div>}

      {loadError !== null && (
        <LoadFailureLine
          line={`The GitHub Apps could not be read. ${loadError}`}
          onRetry={() => void load()}
          testId="github-apps-load-failed"
        />
      )}

      {apps !== null && apps.length === 0 && (
        <div className="t-ui-sm t-muted" data-testid="github-apps-empty">
          No App yet, so runs and agents act as you on pull requests.
        </div>
      )}

      {apps !== null && apps.length > 0 && (
        <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
          {apps.map((app) => (
            <AppRow
              key={app.id}
              app={app}
              busy={busyId === app.id}
              onVerify={() => void onVerify(app.id)}
              onRename={() => setRenaming(app)}
              onRemove={() => setRemoving(app)}
            />
          ))}
        </div>
      )}

      <button
        className="btn btn--default btn--sm"
        style={{ marginTop: 12 }}
        onClick={() => setAdding(true)}
      >
        <Icon.Plus size={12} /> Add GitHub App
      </button>

      {error && (
        <span className="picker-error" role="alert" style={{ display: "block", marginTop: 8 }}>
          ✗ {error}
        </span>
      )}

      {adding && (
        <AddAppDialog
          onClose={() => setAdding(false)}
          onAdd={async (label, appId, privateKey, host) => {
            const created = await api.addGithubApp(label, appId, privateKey, host);
            setApps((prev) => [...(prev ?? []), created]);
            // A list that could not be read is read again, so the new row does
            // not stand alone.
            if (loadError !== null) void load();
            return created;
          }}
          onCheck={async (id) => {
            const updated = await api.verifyGithubApp(id);
            replace(updated);
            return updated;
          }}
        />
      )}

      {renaming && (
        <TextEntryDialog
          title="Rename GitHub App"
          label="App label"
          confirmLabel="Rename"
          initialValue={renaming.label}
          unchangedFrom={renaming.label}
          testId="rename-app-dialog"
          onCancel={() => setRenaming(null)}
          onSubmit={(next) => onRename(renaming, next)}
        />
      )}

      {removing && (
        <div
          className="scrim"
          onClick={(e) => {
            if (e.target === e.currentTarget) setRemoving(null);
          }}
        >
          <FocusTrapDialog
            className="modal"
            aria-labelledby="remove-app-title"
            onClose={() => setRemoving(null)}
          >
            <div className="modal__head">
              <div className="modal__title github-apps__text" id="remove-app-title">
                Remove {removing.label}
              </div>
            </div>
            <div className="modal__body">
              <p className="t-p">
                Runs and agents then act as you on pull requests. The App itself stays on GitHub, and
                its key stays valid there until you delete it.
              </p>
            </div>
            <div className="modal__actions">
              <button className="btn btn--ghost" onClick={() => setRemoving(null)}>
                Cancel
              </button>
              <button
                className="btn btn--danger"
                disabled={busyId === removing.id}
                onClick={() => void onRemove(removing.id)}
              >
                Remove
              </button>
            </div>
          </FocusTrapDialog>
        </div>
      )}
    </section>
  );
}
