/**
 * Project settings → **Remote agents**, the group of the agents that send
 * requests (`EXU-external-agents-settings.md`, per `SET-project-settings.md`
 * SET-FR-AECJ).
 *
 * The connections that let an agent outside the application, such as Claude
 * Code, use this project. Each action writes at once, so the section holds no
 * dirty state.
 */
import { useCallback, useEffect, useRef, useState } from "react";

import * as api from "../api";
import { onExternalConnectionsChanged } from "../externalAgentEvents";
import { logInfo, logWarn } from "../logging";
import type { ExternalConnection, ExternalConnections } from "../types";
import { Modal } from "./TasksPanelParts";
import { errorCode, failureText } from "./externalAgentsText";
import { ExternalAgentDialog } from "./ExternalAgentDialog";
import { formatRelative } from "./ProjectPicker";
import { SettingsCard, SettingsRow } from "./settings/SettingsRow";

const dateOf = (iso: string) => {
  const date = new Date(iso);
  return Number.isNaN(date.getTime())
    ? iso
    : date.toLocaleDateString("en-GB", { day: "numeric", month: "short", year: "numeric" });
};

export function ExternalAgentsSettings() {
  const [state, setState] = useState<ExternalConnections | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [connecting, setConnecting] = useState<HTMLElement | null>(null);
  const [removing, setRemoving] = useState<{ item: ExternalConnection; opener: HTMLElement } | null>(null);
  const connectButton = useRef<HTMLButtonElement>(null);
  /** Drops the answer of a read that a later one replaced, or that came after the section closed. */
  const sequence = useRef(0);

  const failed = useCallback((operation: string, error: unknown) => {
    logWarn(["frontend"], "external agents operation failed", { operation, error: errorCode(error) });
    setProblem(failureText(error));
  }, []);

  const load = useCallback(() => {
    const own = ++sequence.current;
    api
      .listExternalConnections()
      .then((answer) => {
        if (own !== sequence.current) return;
        setState(answer);
        setProblem(null);
      })
      .catch((error: unknown) => {
        if (own === sequence.current) failed("list", error);
      });
  }, [failed]);

  // EXU-FR-APBT.
  useEffect(() => {
    load();
    const subscription = onExternalConnectionsChanged(load);
    subscription.catch((error: unknown) =>
      logWarn(["frontend"], "external agents events are not available", { error: errorCode(error) }),
    );
    return () => {
      sequence.current += 1;
      void subscription.then((stop) => stop()).catch(() => {});
    };
  }, [load]);

  const useNewPort = async () => {
    setBusy(true);
    try {
      const answer = await api.saveCurrentExternalPort();
      sequence.current += 1;
      setState(answer);
      setProblem(null);
      logInfo(["frontend"], "external agents port saved", {});
    } catch (error) {
      failed("save_port", error);
    } finally {
      setBusy(false);
    }
  };

  const remove = async () => {
    if (!removing) return;
    setBusy(true);
    try {
      await api.removeExternalConnection(removing.item.id);
      setRemoving(null);
      // The row that opened the confirmation is gone.
      connectButton.current?.focus();
      load();
    } catch (error) {
      setRemoving(null);
      failed("remove", error);
    } finally {
      setBusy(false);
    }
  };

  const connections = state?.connections ?? [];
  const portInUse = state?.portState === "in_use";
  // EXU-FR-SBLD: the notice took the focus with it.
  const hadNotice = useRef(false);
  useEffect(() => {
    // The author can work in another group of the tab when the notice goes away.
    const lost = document.activeElement === document.body;
    if (hadNotice.current && !portInUse && lost) connectButton.current?.focus();
    hadNotice.current = portInUse;
  }, [portInUse]);
  return (
    <div className="external-agents">
      {problem && (
        <p className="external-agents__problem" role="alert">
          {problem}
        </p>
      )}
      {/* EXU-FR-SBLD */}
      {portInUse && (
        <div className="external-agents__notice" role="status">
          <p>
            Another program uses port {state?.savedPort}, so the connected agents cannot reach
            Synthesis. Close that program and start Synthesis again, or use a new port and connect
            each agent again.
          </p>
          <button
            type="button"
            className="btn btn--default btn--sm"
            disabled={busy}
            onClick={() => void useNewPort()}
          >
            Use a new port
          </button>
        </div>
      )}
      {/* EXU-FR-BCHN */}
      {connections.length > 0 && state?.portState === "unavailable" && (
        <div className="external-agents__notice" role="status">
          <p>The connection service did not start. Start Synthesis again.</p>
        </div>
      )}
      <SettingsCard>
        <SettingsRow
          setting="project/remote-agents:connect"
          below={
            <>
              {/* EXU-FR-UQTF */}
              <p className="external-agents__note">
                Synthesis must run with this project open. Agents on this computer only.
              </p>
              {state === null && !problem && <p role="status">Loading the connected agents…</p>}
              {state !== null && connections.length === 0 && <p>No agent is connected.</p>}
              {connections.length > 0 && (
                <ul className="external-agents__list">
                  {connections.map((item) => (
                    <li key={item.id} className="external-agent" aria-label={item.name}>
                      <div className="external-agent__text">
                        <span className="external-agent__name">{item.name}</span>
                        <span className="external-agent__facts">
                          Created {dateOf(item.createdAt)}
                          <span aria-hidden="true"> · </span>
                          {item.lastUsedAt ? `Last used ${formatRelative(item.lastUsedAt)}` : "Not used yet"}
                        </span>
                      </div>
                      <button
                        type="button"
                        className="btn btn--ghost btn--sm"
                        aria-label={`Remove ${item.name}`}
                        onClick={(event) => setRemoving({ item, opener: event.currentTarget })}
                      >
                        Remove
                      </button>
                    </li>
                  ))}
                </ul>
              )}
            </>
          }
        >
          {state !== null && (
            <button
              ref={connectButton}
              type="button"
              className="btn btn--default"
              disabled={portInUse}
              onClick={(event) => setConnecting(event.currentTarget)}
            >
              Connect an agent
            </button>
          )}
        </SettingsRow>
      </SettingsCard>

      {connecting && (
        <ExternalAgentDialog
          taken={connections.map((item) => item.name)}
          returnFocus={connecting}
          onCreated={load}
          onClose={() => setConnecting(null)}
        />
      )}

      {/* EXU-FR-SKKU */}
      {removing && (
        <Modal
          label="Remove agent"
          onClose={() => setRemoving(null)}
          returnFocus={removing.opener}
        >
          <div className="modal__head">
            <div className="modal__title">Remove agent</div>
          </div>
          <div className="modal__body">
            <p className="t-ui-sm">
              Remove {removing.item.name}? The agent that uses it loses its access at once.
            </p>
          </div>
          <div className="modal__actions">
            <button type="button" className="btn btn--ghost" onClick={() => setRemoving(null)}>
              Cancel
            </button>
            <button
              type="button"
              className="btn btn--danger"
              disabled={busy}
              onClick={() => void remove()}
            >
              Remove
            </button>
          </div>
        </Modal>
      )}
    </div>
  );
}
