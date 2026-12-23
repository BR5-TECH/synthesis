/**
 * The dialog that connects an external agent (`EXU-external-agents-settings.md`
 * EXU-FR-FOSH to EXU-FR-ODPT).
 *
 * It asks for a name, and then shows the token one time. The token is in the
 * state of this component alone, so it is gone when the dialog closes. It is in
 * no log record.
 */
import { useEffect, useRef, useState, type FormEvent } from "react";

import * as api from "../api";
import { logInfo, logWarn } from "../logging";
import type { CreatedConnection } from "../types";
import { Modal } from "./DraftsPanelParts";
import { claudeCommand, errorCode, failureText, freeName } from "./externalAgentsText";

function CopyRow({ label, value, first }: { label: string; value: string; first?: boolean }) {
  const button = useRef<HTMLButtonElement>(null);
  // EXU-FR-CTXY: a second Enter on `Create` copies here. It must not close the
  // dialog, because the token shows one time.
  useEffect(() => {
    if (first) button.current?.focus();
  }, [first]);
  const [state, setState] = useState<"idle" | "copied" | "failed">("idle");
  const copy = async () => {
    try {
      if (!navigator.clipboard?.writeText) throw new Error("no clipboard");
      await navigator.clipboard.writeText(value);
      setState("copied");
    } catch {
      logWarn(["frontend"], "external agent data could not be copied", { field: label });
      setState("failed");
    }
  };
  return (
    <div className="external-agent-copy">
      <span className="external-agent-copy__label">{label}</span>
      <code className="external-agent-copy__value">{value}</code>
      <button
        ref={button}
        type="button"
        className="btn btn--default btn--sm"
        aria-label={`Copy ${label}`}
        onClick={() => void copy()}
      >
        Copy
      </button>
      <span className="external-agent-copy__state" role="status">
        {state === "copied" ? "Copied" : state === "failed" ? "Select the text and copy it." : ""}
      </span>
    </div>
  );
}

export function ExternalAgentDialog({
  taken,
  returnFocus,
  onCreated,
  onClose,
}: {
  taken: readonly string[];
  returnFocus: HTMLElement;
  onCreated: () => void;
  onClose: () => void;
}) {
  const [name, setName] = useState(() => freeName(taken));
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [created, setCreated] = useState<CreatedConnection | null>(null);

  const create = async (event: FormEvent) => {
    event.preventDefault();
    if (busy) return;
    setBusy(true);
    setProblem(null);
    try {
      const answer = await api.createExternalConnection(name.trim());
      logInfo(["frontend"], "external agent connected", { connection: answer.connection.id });
      setCreated(answer);
      onCreated();
    } catch (error) {
      logWarn(["frontend"], "external agent could not be connected", { error: errorCode(error) });
      setProblem(failureText(error));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal
      label="Connect an agent"
      className="external-agent-dialog"
      onClose={onClose}
      returnFocus={returnFocus}
      closeOnScrim={created === null}
    >
      <div className="modal__head">
        <div className="modal__title">
          {created ? `${created.connection.name} is connected` : "Connect an agent"}
        </div>
      </div>
      {created ? (
        <>
          <div className="modal__body external-agent-dialog__done">
            <p className="t-ui-sm">
              Copy this now. Synthesis does not show the token again.
            </p>
            <CopyRow label="Claude Code" value={claudeCommand(created)} first />
            <h3 className="external-agent-dialog__other">Another agent</h3>
            <CopyRow label="URL" value={created.url} />
            <CopyRow label="Token" value={created.token} />
          </div>
          <div className="modal__actions">
            <button type="button" className="btn btn--primary" onClick={onClose}>
              Done
            </button>
          </div>
        </>
      ) : (
        <form onSubmit={(event) => void create(event)}>
          <div className="modal__body">
            <div className="external-agent-dialog__field">
              <label htmlFor="external-agent-name">Name</label>
              <input
                id="external-agent-name"
                className="input"
                value={name}
                autoFocus
                spellCheck={false}
                autoCapitalize="off"
                aria-invalid={problem !== null}
                aria-describedby={problem ? "external-agent-problem" : "external-agent-hint"}
                onChange={(event) => setName(event.target.value)}
              />
              <span id="external-agent-hint" className="external-agent-dialog__hint">
                The name of the agent in your discussions.
              </span>
            </div>
            {problem && (
              <p id="external-agent-problem" className="external-agents__problem" role="alert">
                {problem}
              </p>
            )}
          </div>
          <div className="modal__actions">
            <button type="button" className="btn btn--ghost" onClick={onClose}>
              Cancel
            </button>
            <button type="submit" className="btn btn--primary" disabled={busy}>
              Create
            </button>
          </div>
        </form>
      )}
    </Modal>
  );
}
