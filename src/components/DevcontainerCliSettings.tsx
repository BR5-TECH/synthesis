/**
 * Global settings → Docker → **Dev container CLI** (GLS-FR-AGPG, GLS-FR-RQSP).
 *
 * A path field, a Verify action and a status line for `@devcontainers/cli` on
 * this machine. A change of the path persists at once through "save
 * devcontainer cli" and makes the status unverified, so the subsection holds no
 * dirty state and takes no part in the save-before-close sweep.
 */
import { SettingsCard, SettingsRow } from "./settings/SettingsRow";
import { isImeComposing } from "../imeComposition";
import { useEffect, useRef, useState } from "react";

import * as api from "../api";
import { logInfo, logWarn } from "../logging";
import type { DevcontainerCli, DevcontainerCliFailure } from "../types";

/** GLS-FR-RQSP: a verification failure, in words. */
export function devcontainerCliFailureMessage(error: unknown): string {
  const failure = error as Partial<DevcontainerCliFailure> | null;
  switch (failure?.code) {
    case "not_found":
      return "Not found. Install it with npm install -g @devcontainers/cli, or type its path.";
    case "not_executable":
      return "The file at this path is not executable.";
    case "timed_out":
      return "The dev container CLI did not answer in time.";
    case "failed":
      return failure.message ? `The dev container CLI failed: ${failure.message}` : "The dev container CLI failed.";
    default:
      return String(error instanceof Error ? error.message : (error ?? "")) || "The verification failed.";
  }
}

/** The text of a failed save, for a log record. The store answers a string. */
function devcontainerCliSaveReason(reason: unknown): string {
  return typeof reason === "string" ? reason : reason instanceof Error ? reason.message : "unknown";
}

export function DevcontainerCliSettings() {
  const [cli, setCli] = useState<DevcontainerCli | null>(null);
  const [path, setPath] = useState("");
  const [detected, setDetected] = useState(false);
  const [verifying, setVerifying] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);
  const live = useRef(true);

  useEffect(() => {
    live.current = true;
    return () => {
      live.current = false;
    };
  }, []);

  useEffect(() => {
    api
      .loadDevcontainerCli()
      .then(async (loaded) => {
        if (!live.current) return;
        setCli(loaded);
        setPath(loaded.path);
        // GLS-FR-AGPG: an empty field is filled from detection and marked.
        if (loaded.path === "") {
          const found = await api.detectDevcontainerCli();
          if (live.current && found.path) {
            setPath(found.path);
            setDetected(true);
          }
        }
      })
      .catch((reason) => {
        logWarn(["frontend"], "the dev container CLI could not be read", { reason: String(reason) });
      });
  }, []);

  const commit = async () => {
    if (!cli || path.trim() === cli.path) return;
    setFailure(null);
    try {
      const saved = await api.saveDevcontainerCli(path.trim());
      if (live.current) setCli(saved);
    } catch (reason) {
      // The author sees a sentence, and the record keeps what the backend said.
      logWarn(["frontend"], "the dev container CLI path could not be saved", {
        reason: devcontainerCliSaveReason(reason),
      });
      if (live.current) setFailure("The path could not be saved. The stored path is unchanged.");
    }
  };

  const verify = async () => {
    setVerifying(true);
    setFailure(null);
    try {
      if (cli && path.trim() !== cli.path) {
        const saved = await api.saveDevcontainerCli(path.trim());
        if (live.current) setCli(saved);
      }
      const verified = await api.verifyDevcontainerCli();
      logInfo(["frontend"], "dev container CLI verified", { version: verified.version ?? "" });
      if (live.current) {
        setCli(verified);
        setDetected(false);
      }
    } catch (reason) {
      const message = devcontainerCliFailureMessage(reason);
      logWarn(["frontend"], "dev container CLI verification failed", { reason: message });
      if (live.current) {
        setFailure(message);
        setCli((current) => (current ? { ...current, state: "unverified", version: null } : current));
      }
    } finally {
      if (live.current) setVerifying(false);
    }
  };

  return (
    <SettingsCard title="Dev container CLI">
      <SettingsRow
        setting="global/docker:devcontainer-cli"
        htmlFor="devcontainer-cli-path"
        wide
        below={
          <>
            {detected && <span>Found on this machine. </span>}
            <span aria-live="polite" data-testid="devcontainer-cli-status">
              {failure
                ? failure
                : cli?.state === "verified"
                  ? `Verified — dev container CLI ${cli.version ?? ""}.`.replace(" .", ".")
                  : "Not verified yet."}
            </span>
          </>
        }
      >
        <div className="set-field">
          <input
            id="devcontainer-cli-path"
            className="input input--mono"
            type="text"
            value={path}
            placeholder="/usr/local/bin/devcontainer"
            onChange={(e) => {
              setPath(e.target.value);
              setDetected(false);
            }}
            onBlur={() => void commit()}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !isImeComposing(e)) void commit();
            }}
          />
          <button
            type="button"
            className="btn btn--default"
            aria-label="Verify the dev container CLI"
            onClick={() => void verify()}
            disabled={verifying || cli === null}
          >
            {verifying ? "Verifying…" : "Verify"}
          </button>
        </div>
      </SettingsRow>
    </SettingsCard>
  );
}
