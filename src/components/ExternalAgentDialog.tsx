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
import { claudeCommand, errorCode, failureText, freeName, stdioConfig } from "./externalAgentsText";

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
      {/* It takes the focus, so the keyboard can scroll a long value. */}
      <code className="external-agent-copy__value" tabIndex={0} role="group" aria-label={label}>
        {value}
      </code>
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

const CHOICES = [
  ["claude", "Claude Code"],
  ["stdio", "Local command"],
  ["other", "Other"],
] as const;
type Choice = (typeof CHOICES)[number][0];

/** EXU-FR-CTXY: the connection data, for one kind of app at a time. */
function ConnectionData({ created }: { created: CreatedConnection }) {
  // Null until the author chooses, so only the first view takes the focus.
  const [chosen, setChosen] = useState<Choice | null>(null);
  const choice = chosen ?? "claude";
  return (
    <>
      <div className="dm-seg external-agent-dialog__choice" role="radiogroup" aria-label="Kind of app">
        {CHOICES.map(([value, label]) => (
          <button
            key={value}
            type="button"
            role="radio"
            aria-checked={choice === value}
            className="dm-seg__btn"
            data-active={choice === value || undefined}
            onClick={() => setChosen(value)}
          >
            {label}
          </button>
        ))}
      </div>
      {choice === "claude" && (
        <CopyRow label="Command" value={claudeCommand(created)} first={chosen === null} />
      )}
      {/* EXU-FR-GPRM */}
      {choice === "stdio" && (
        <>
          <p className="t-ui-sm">
            For an app that starts its MCP servers with a command, such as Claude Desktop. Add this
            to the MCP configuration of the app. It uses mcp-proxy, which needs uv on this
            computer.
          </p>
          <CopyRow label="Configuration" value={stdioConfig(created)} />
        </>
      )}
      {/* EXU-FR-AMTG */}
      {choice === "other" && (
        <>
          <p className="t-ui-sm">For an app that connects to an MCP server over HTTP.</p>
          <CopyRow label="URL" value={created.url} />
          <CopyRow label="Token" value={created.token} />
        </>
      )}
    </>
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
            <ConnectionData created={created} />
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
