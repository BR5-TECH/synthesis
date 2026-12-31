/**
 * The dialogs of the Remote agents section: trust of a host, the token of an
 * address, and the confirmation of a removal (`RAS-remote-agents-settings.md`).
 */
import { useState } from "react";

import { isPlainRemote, PLAIN_HTTP_WARNING } from "../plainHttp";
import type { RemoteAgentAddress } from "../types";
import { TRUST_SENTENCE } from "./remoteAgentsText";
import { Modal } from "./TasksPanelParts";

interface DialogProps {
  address: RemoteAgentAddress;
  returnFocus: HTMLElement | null;
  onClose: () => void;
}

/** RAS-FR-NRRS: shown for an address or an origin that is not encrypted. */
export function PlainHttpWarning() {
  return (
    <p className="remote-plain" role="status" data-testid="remote-plain-warning">
      {PLAIN_HTTP_WARNING}
    </p>
  );
}

/** RAS-FR-IDRM, RAS-FR-CYFS: `host` is the origin that the author trusts. */
export function TrustAddressDialog({
  address,
  host,
  returnFocus,
  onClose,
  onTrust,
}: DialogProps & { host: string; onTrust: () => void }) {
  return (
    <Modal label="Trust this address?" onClose={onClose} returnFocus={returnFocus}>
      <div className="modal__head">
        <div className="modal__title">Trust this address?</div>
      </div>
      <div className="modal__body" data-testid="remote-trust-dialog">
        <dl className="remote-facts">
          <dt>Address</dt>
          <dd>{address.url}</dd>
          <dt>Host</dt>
          <dd>{host}</dd>
        </dl>
        <p className="t-ui-sm">{TRUST_SENTENCE}</p>
        {isPlainRemote(host) && <PlainHttpWarning />}
      </div>
      <div className="modal__actions">
        <button type="button" className="btn btn--ghost" onClick={onClose}>
          Cancel
        </button>
        <button type="button" className="btn btn--primary" onClick={onTrust}>
          Trust
        </button>
      </div>
    </Modal>
  );
}

/** RAS-FR-NPJB: the field hides its value, and no stored token is shown. */
export function RemoteTokenDialog({
  address,
  returnFocus,
  onClose,
  onSave,
  onClear,
}: DialogProps & { onSave: (token: string) => void; onClear: () => void }) {
  const [token, setToken] = useState("");
  // The token also goes to each other origin that the author trusts.
  const trusted = [...address.agents, ...address.conversations].filter(
    (agent) => agent.origin && agent.reason !== "untrusted_host",
  );
  const plain = [address.url, ...trusted.map((agent) => agent.origin!)].some(isPlainRemote);
  return (
    <Modal
      label="Token of this address"
      onClose={onClose}
      returnFocus={returnFocus}
      closeOnScrim={false}
    >
      <form
        onSubmit={(event) => {
          event.preventDefault();
          if (token.trim()) onSave(token.trim());
        }}
      >
        <div className="modal__head">
          <div className="modal__title">Token of this address</div>
        </div>
        <div className="modal__body" data-testid="remote-token-dialog">
          <label className="remote-token">
            <span className="t-ui-sm">Token for {address.url}</span>
            <input
              className="input input--mono"
              type="password"
              autoComplete="off"
              autoFocus
              value={token}
              onChange={(event) => setToken(event.target.value)}
            />
          </label>
          <p className="t-ui-xs t-muted">Sent as a bearer token. It stays on this computer.</p>
          {plain && <PlainHttpWarning />}
        </div>
        <div className="modal__actions">
          {address.hasToken && (
            <button type="button" className="btn btn--danger remote-token__clear" onClick={onClear}>
              Remove token
            </button>
          )}
          <button type="button" className="btn btn--ghost" onClick={onClose}>
            Cancel
          </button>
          <button type="submit" className="btn btn--primary" disabled={!token.trim()}>
            Save token
          </button>
        </div>
      </form>
    </Modal>
  );
}

export function RemoveAddressDialog({
  address,
  returnFocus,
  onClose,
  onRemove,
}: DialogProps & { onRemove: () => void }) {
  return (
    <Modal label="Remove address" onClose={onClose} returnFocus={returnFocus}>
      <div className="modal__head">
        <div className="modal__title">Remove address</div>
      </div>
      <div className="modal__body">
        <p className="t-ui-sm">
          Remove {address.url} from the project? Its agents get no more work, and its token is
          removed from this computer.
        </p>
      </div>
      <div className="modal__actions">
        <button type="button" className="btn btn--ghost" onClick={onClose}>
          Cancel
        </button>
        <button type="button" className="btn btn--danger" onClick={onRemove}>
          Remove
        </button>
      </div>
    </Modal>
  );
}
