/**
 * The backend dialog (`PAS-protocol-agent-settings.md` PAS-FR-EAJR through
 * PAS-FR-TWHM): a modal of the wide modal kind, and the only overlay open
 * (`SNV-shell-navigation.md` SNV-FR-56, through `Modal`).
 *
 * The Connection group holds typed edits. Only a successful **Verify** stores
 * them, and a new backend exists only after its first successful Verify
 * (PAS-FR-RTYG). The other groups change the stored backend at once
 * (PAS-FR-NRDH). The typed secret goes to "verify protocol backend" and
 * nowhere else: no status line, error, or log record holds it (PAS-FR-TWHM).
 */
import { useEffect, useId, useRef, useState } from "react";

import * as api from "../api";
import { isImeComposing } from "../imeComposition";
import { logInfo, logWarn } from "../logging";
import { isPlainRemote, PLAIN_ENDPOINT_WARNING } from "../plainHttp";
import type { ProtocolBackend, ProtocolBackendSettings } from "../types";
import { Modal } from "./TasksPanelParts";
import { Field } from "./McpDialogFields";
import {
  CapabilitiesGroup,
  CodeExchangeGroup,
  Group,
  PermissionsGroup,
  Refusal,
  StagesGroup,
  type SettingsGroup,
} from "./ProtocolBackendGroups";
import {
  ACP_TRANSPORTS,
  configFromForm,
  connectionEdited,
  connectionFromBackend,
  emptyConnection,
  errorCodeOf,
  formatVerifiedAt,
  isContainer,
  isKnownAuth,
  type ConnectionForm,
} from "./protocolBackendForm";
import { protocolErrorMessage, stateLabel } from "./protocolBackendText";

export interface ProtocolBackendDialogProps {
  /** The stored backend, or `null` for **Add backend**. */
  backend: ProtocolBackend | null;
  /** A verification or a settings change stored this record. */
  onSaved: (backend: ProtocolBackend) => void;
  /** PAS-FR-LJOF: the backends that remain after a removal. */
  onRemoved: (backends: ProtocolBackend[]) => void;
  onClose: () => void;
  returnFocus?: HTMLElement | null;
}

/** PAS-FR-DAPW / PAS-FR-RTYG: the status line under **Verify**. */
function statusText(
  stored: ProtocolBackend | null,
  edited: boolean,
  verifying: boolean,
): string {
  if (verifying) return "Verifying…";
  if (!stored) return "Not verified. Verify to add the backend.";
  if (edited) return "Not verified. Verify to store the changes.";
  if (stored.state === "verified") {
    const at = formatVerifiedAt(stored.verifiedAt);
    return at ? `Verified · ${at}` : "Verified";
  }
  return stateLabel(stored.state);
}

export function ProtocolBackendDialog({
  backend,
  onSaved,
  onRemoved,
  onClose,
  returnFocus,
}: ProtocolBackendDialogProps) {
  const id = useId();
  const [stored, setStored] = useState<ProtocolBackend | null>(backend);
  const [form, setForm] = useState<ConnectionForm>(() =>
    backend ? connectionFromBackend(backend) : emptyConnection(),
  );
  const [verifying, setVerifying] = useState(false);
  const [verifyError, setVerifyError] = useState<string | null>(null);
  const [refusals, setRefusals] = useState<Partial<Record<SettingsGroup, string>>>({});
  const [confirmRemove, setConfirmRemove] = useState(false);
  const [removeError, setRemoveError] = useState<string | null>(null);
  const alive = useRef(true);
  const removeButton = useRef<HTMLButtonElement>(null);
  const confirmButton = useRef<HTMLButtonElement>(null);
  // Set when the confirmation closes without a removal, so focus goes back
  // to Remove backend after it renders again.
  const refocusRemove = useRef(false);

  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
    };
  }, []);

  // PAS-FR-LJOF: the confirmation takes focus on its Remove button. When it
  // closes without a removal, focus goes back to Remove backend.
  useEffect(() => {
    if (confirmRemove) {
      confirmButton.current?.focus();
    } else if (refocusRemove.current) {
      refocusRemove.current = false;
      removeButton.current?.focus();
    }
  }, [confirmRemove]);

  const cancelRemove = () => {
    refocusRemove.current = true;
    setConfirmRemove(false);
  };

  // PAS-FR-LJOF: while the confirmation shows, Escape cancels the
  // confirmation and not the dialog. This listener is on the document, so it
  // runs before the dialog's own listener on the window, and the dialog skips
  // an Escape that has its default prevented.
  useEffect(() => {
    if (!confirmRemove) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.defaultPrevented || isImeComposing(event)) return;
      event.preventDefault();
      refocusRemove.current = true;
      setConfirmRemove(false);
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [confirmRemove]);

  const edited = connectionEdited(form, stored);
  const container = isContainer(form);
  const unknownAuth = !isKnownAuth(form.authKind);
  const storedSecret =
    stored !== null && stored.auth.kind === "bearer" && stored.keyState === "set";

  // PAS-FR-RTYG: an edit changes the form alone, and the verification error
  // of the old values goes away with them.
  const change = (patch: Partial<ConnectionForm>) => {
    setForm((current) => {
      const next = { ...current, ...patch };
      // PAS-FR-HSLB: Container (stdio) offers None alone.
      if (isContainer(next) && next.authKind === "bearer") next.authKind = "none";
      return next;
    });
    setVerifyError(null);
  };

  // PAS-FR-DAPW: verify the Connection group, and store it on success.
  const onVerify = async () => {
    const config = configFromForm(form);
    setVerifying(true);
    setVerifyError(null);
    logInfo(["frontend", "ai"], "protocol backend verify started", {
      id: stored?.id ?? null,
      protocol: config.protocol,
      transport: config.transport,
      auth: config.auth.kind,
    });
    try {
      const next = await api.verifyProtocolBackend(
        stored?.id ?? null,
        stored ? null : form.name.trim(),
        config,
      );
      if (!alive.current) return;
      setStored(next);
      setForm(connectionFromBackend(next));
      onSaved(next);
      logInfo(["frontend", "ai"], "protocol backend verified", {
        id: next.id,
        state: next.state,
      });
    } catch (e) {
      if (!alive.current) return;
      setVerifyError(protocolErrorMessage(e));
      logWarn(["frontend", "ai"], "protocol backend verify failed", {
        id: stored?.id ?? null,
        error: errorCodeOf(e),
      });
    } finally {
      if (alive.current) setVerifying(false);
    }
  };

  // PAS-FR-NRDH: a change of settings goes to the backend at once.
  const apply = async (group: SettingsGroup, settings: ProtocolBackendSettings): Promise<boolean> => {
    if (!stored) return false;
    setRefusals((current) => ({ ...current, [group]: undefined }));
    try {
      const next = await api.updateProtocolBackendSettings(stored.id, settings);
      if (!alive.current) return true;
      setStored(next);
      onSaved(next);
      logInfo(["frontend", "ai"], "protocol backend settings changed", {
        id: next.id,
        group,
      });
      return true;
    } catch (e) {
      if (!alive.current) return false;
      setRefusals((current) => ({ ...current, [group]: protocolErrorMessage(e) }));
      logWarn(["frontend", "ai"], "protocol backend settings refused", {
        id: stored.id,
        group,
        error: errorCodeOf(e),
      });
      return false;
    }
  };

  // PAS-FR-NRDH: the name of an existing backend changes when the field
  // leaves focus. A refused name returns to the stored one.
  const commitName = () => {
    if (!stored) return;
    const name = form.name.trim();
    if (name === stored.name) return;
    void apply("name", { name }).then((ok) => {
      if (!ok && alive.current) setForm((current) => ({ ...current, name: stored.name }));
    });
  };

  // PAS-FR-LJOF: remove after the confirmation in place.
  const onRemove = async () => {
    if (!stored) return;
    setRemoveError(null);
    try {
      const list = await api.removeProtocolBackend(stored.id);
      logInfo(["frontend", "ai"], "protocol backend removed", { id: stored.id });
      if (!alive.current) return;
      onRemoved(list);
      onClose();
    } catch (e) {
      if (!alive.current) return;
      setRemoveError(protocolErrorMessage(e));
      logWarn(["frontend", "ai"], "protocol backend remove failed", {
        id: stored.id,
        error: errorCodeOf(e),
      });
    }
  };

  const title = stored ? stored.name : "Add backend";
  const status = statusText(stored, edited, verifying);
  const verified = !edited && !verifying && stored?.state === "verified";

  return (
    <Modal
      label={title}
      onClose={onClose}
      returnFocus={returnFocus}
      closeOnScrim={false}
      className="modal--wide mcp-dialog protocol-dialog"
    >
      <div className="modal__head">
        <div className="modal__title">{title}</div>
      </div>
      <div className="modal__body" data-testid="protocol-backend-dialog">
        <Group title="Connection" testId="protocol-dialog-connection">
          <Field label="Name" problem={refusals.name}>
            {({ id: fieldId, describedBy, invalid }) => (
              <input
                id={fieldId}
                className="input"
                value={form.name}
                aria-invalid={invalid}
                aria-describedby={describedBy}
                data-testid="protocol-dialog-name"
                onChange={(event) => setForm((c) => ({ ...c, name: event.target.value }))}
                onBlur={commitName}
              />
            )}
          </Field>

          {/* PAS-FR-ZRLP: fixed once the backend exists. */}
          <fieldset className="mcp-dialog__choice" disabled={stored !== null}>
            <legend className="mcp-dialog__label">Protocol</legend>
            <div className="mcp-dialog__radios">
              {(["a2a", "acp"] as const).map((protocol) => (
                <label key={protocol} className="mcp-dialog__radio">
                  <input
                    type="radio"
                    name={`${id}-protocol`}
                    value={protocol}
                    checked={form.protocol === protocol}
                    onChange={() => change({ protocol })}
                  />
                  {protocol === "a2a" ? "A2A" : "ACP"}
                </label>
              ))}
            </div>
          </fieldset>

          {form.protocol === "a2a" ? (
            <Field
              label="Agent URL"
              hint="Synthesis reads the Agent Card from /.well-known/agent-card.json under this URL."
            >
              {({ id: fieldId }) => (
                <input
                  id={fieldId}
                  className="input input--mono"
                  value={form.url}
                  spellCheck={false}
                  data-testid="protocol-dialog-url"
                  onChange={(event) => change({ url: event.target.value })}
                />
              )}
            </Field>
          ) : (
            <>
              <fieldset className="mcp-dialog__choice">
                <legend className="mcp-dialog__label">Transport</legend>
                <div className="mcp-dialog__radios">
                  {ACP_TRANSPORTS.map((transport) => (
                    <label key={transport.value} className="mcp-dialog__radio">
                      <input
                        type="radio"
                        name={`${id}-transport`}
                        value={transport.value}
                        checked={form.acpTransport === transport.value}
                        onChange={() => change({ acpTransport: transport.value })}
                      />
                      {transport.label}
                    </label>
                  ))}
                </div>
              </fieldset>
              {container ? (
                <>
                  <Field label="Image">
                    {({ id: fieldId }) => (
                      <input
                        id={fieldId}
                        className="input input--mono"
                        value={form.image}
                        spellCheck={false}
                        data-testid="protocol-dialog-image"
                        onChange={(event) => change({ image: event.target.value })}
                      />
                    )}
                  </Field>
                  <Field label="Command" hint="One argument on each line.">
                    {({ id: fieldId }) => (
                      <textarea
                        id={fieldId}
                        className="input input--mono mcp-dialog__args"
                        rows={3}
                        value={form.command}
                        spellCheck={false}
                        data-testid="protocol-dialog-command"
                        onChange={(event) => change({ command: event.target.value })}
                      />
                    )}
                  </Field>
                  <Field label="Environment variables" hint="One NAME=value entry on each line.">
                    {({ id: fieldId }) => (
                      <textarea
                        id={fieldId}
                        className="input input--mono mcp-dialog__args"
                        rows={3}
                        value={form.envVars}
                        spellCheck={false}
                        data-testid="protocol-dialog-env"
                        onChange={(event) => change({ envVars: event.target.value })}
                      />
                    )}
                  </Field>
                </>
              ) : (
                <Field label="Endpoint">
                  {({ id: fieldId }) => (
                    <input
                      id={fieldId}
                      className="input input--mono"
                      value={form.url}
                      spellCheck={false}
                      data-testid="protocol-dialog-endpoint"
                      onChange={(event) => change({ url: event.target.value })}
                    />
                  )}
                </Field>
              )}
            </>
          )}

          {/* PAS-FR-RLAE */}
          {!container && isPlainRemote(form.url) && (
            <p className="protocol-dialog__plain" role="status" data-testid="protocol-dialog-plain">
              {PLAIN_ENDPOINT_WARNING}
            </p>
          )}

          <Field
            label="Authentication"
            hint={
              unknownAuth
                ? "This backend uses a sign-in method that this version does not know. Choose None or Bearer token, and verify again."
                : undefined
            }
          >
            {({ id: fieldId }) => (
              <select
                id={fieldId}
                className="select"
                value={form.authKind}
                data-testid="protocol-dialog-auth"
                onChange={(event) => change({ authKind: event.target.value, secret: "" })}
              >
                {unknownAuth && (
                  <option value={form.authKind} disabled>
                    Unknown sign-in method
                  </option>
                )}
                <option value="none">None</option>
                {!container && <option value="bearer">Bearer token</option>}
              </select>
            )}
          </Field>

          {form.authKind === "bearer" && !container && (
            <Field
              label="Token"
              hint={
                storedSecret
                  ? "An empty field keeps the stored token."
                  : stored?.keyState === "unavailable"
                    ? "The stored token cannot be read. Enter it again."
                    : undefined
              }
            >
              {({ id: fieldId }) => (
                <input
                  id={fieldId}
                  type="password"
                  autoComplete="off"
                  className="input input--mono"
                  value={form.secret}
                  placeholder={storedSecret && stored?.maskedHint ? `••••${stored.maskedHint}` : ""}
                  data-testid="protocol-dialog-secret"
                  onChange={(event) => change({ secret: event.target.value })}
                />
              )}
            </Field>
          )}

          <div className="protocol-dialog__verify">
            <button
              type="button"
              className="btn btn--default btn--sm"
              disabled={verifying}
              onClick={() => void onVerify()}
            >
              Verify
            </button>
            <p
              className={
                verified
                  ? "protocol-dialog__status protocol-dialog__status--ok"
                  : "protocol-dialog__status"
              }
              role="status"
              data-testid="protocol-dialog-status"
              data-edited={edited}
            >
              {status}
            </p>
          </div>
          {verifyError && (
            <p className="mcp-dialog__problem protocol-dialog__verify-error" role="alert" data-testid="protocol-dialog-verify-error">
              {verifyError}
            </p>
          )}
        </Group>

        <CapabilitiesGroup backend={stored} />

        {!stored && (
          <p className="t-ui-xs t-muted protocol-dialog__pending" data-testid="protocol-dialog-pending">
            Verify the backend to choose its stages, code exchange, and permissions.
          </p>
        )}
        <StagesGroup backend={stored} protocol={form.protocol} refusal={refusals.stages} apply={apply} />
        <CodeExchangeGroup
          backend={stored}
          protocol={form.protocol}
          refusal={refusals.exchange}
          terminalRefusal={refusals.terminal}
          apply={apply}
        />
        <PermissionsGroup
          backend={stored}
          protocol={form.protocol}
          refusal={refusals.permissions}
          apply={apply}
        />
      </div>
      <div className="modal__actions protocol-dialog__actions">
        {stored &&
          (confirmRemove ? (
            <div className="protocol-dialog__confirm" role="group" aria-label="Confirm removal" data-testid="protocol-dialog-confirm-remove">
              <span className="t-ui-sm">
                Remove {stored.name}? Projects that bind it cannot start runs of that stage until
                another agent is chosen.
              </span>
              <button
                ref={confirmButton}
                type="button"
                className="btn btn--danger btn--sm"
                onClick={() => void onRemove()}
              >
                Remove
              </button>
              <button type="button" className="btn btn--ghost btn--sm" onClick={cancelRemove}>
                Keep
              </button>
            </div>
          ) : (
            <button
              ref={removeButton}
              type="button"
              className="btn btn--danger btn--sm"
              onClick={() => setConfirmRemove(true)}
            >
              Remove backend
            </button>
          ))}
        <Refusal text={removeError} />
        <button type="button" className="btn btn--primary btn--sm protocol-dialog__done" onClick={onClose}>
          Done
        </button>
      </div>
    </Modal>
  );
}
