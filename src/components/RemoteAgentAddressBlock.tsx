/**
 * One address of the Remote agents section with its agents
 * (`RAS-remote-agents-settings.md` RAS-FR-TBOX, RAS-FR-KXTE). The block writes
 * nothing itself: each action is a callback of the section.
 */
import { useEffect, useRef, useState } from "react";

import { isPlainRemote } from "../plainHttp";
import type { RemoteAgent, RemoteAgentAddress, RemoteAgentApproval } from "../types";
import { PlainHttpWarning } from "./RemoteAgentDialogs";
import { addressState, AUTO_HAS_NO_EFFECT, REASON_TEXT } from "./remoteAgentsText";
import { RemoteConversationRow, type ConversationActions } from "./RemoteConversationRow";

export interface AddressActions extends ConversationActions {
  onToken: (opener: HTMLElement) => void;
  onRemove: (opener: HTMLElement) => void;
  onEdit: (url: string, refused: (text: string) => void) => Promise<boolean>;
  onSetting: (agent: RemoteAgent, enabled: boolean, approval: RemoteAgentApproval) => void;
}

function AgentRow({
  agent,
  trusted,
  actions,
}: {
  agent: RemoteAgent;
  trusted: boolean;
  actions: AddressActions;
}) {
  // RAS-FR-OUVM: a record with no card has nothing to switch.
  const usable = agent.reason !== "no_a2a_card";
  return (
    <li className="remote-agent" data-testid="remote-agent" data-off={!agent.enabled || undefined}>
      <div className="remote-agent__main">
        <div className="remote-agent__text">
          <span className="remote-agent__name">{agent.name}</span>
          {agent.description && (
            <span className="remote-agent__description">{agent.description}</span>
          )}
          {usable && agent.inputModes.length > 0 && (
            <span className="remote-agent__facts">Accepts {agent.inputModes.join(", ")}</span>
          )}
        </div>
        {usable && (
          <div className="remote-agent__controls">
            <select
              className="select select--sm"
              aria-label={`Approval for ${agent.name}`}
              value={agent.approval}
              onChange={(event) =>
                actions.onSetting(agent, agent.enabled, event.target.value as RemoteAgentApproval)
              }
            >
              <option value="ask">Ask first</option>
              <option value="auto">Send without asking</option>
            </select>
            <input
              type="checkbox"
              role="switch"
              className="set-switch"
              aria-label={`Use ${agent.name}`}
              checked={agent.enabled}
              onChange={(event) => actions.onSetting(agent, event.target.checked, agent.approval)}
            />
          </div>
        )}
      </div>
      {agent.reason && (
        <p className="remote-agent__reason" data-testid="remote-agent-reason">
          {REASON_TEXT[agent.reason]}
        </p>
      )}
      {usable && !trusted && agent.approval === "auto" && (
        <p className="remote-agent__reason">{AUTO_HAS_NO_EFFECT}</p>
      )}
      {agent.reason === "untrusted_host" && agent.origin && (
        <button
          type="button"
          className="btn btn--default btn--sm remote-agent__trust"
          onClick={(event) => actions.onTrust(agent.origin!, agent.origin, event.currentTarget)}
        >
          Trust {agent.origin}…
        </button>
      )}
    </li>
  );
}

export function RemoteAgentAddressBlock({
  address,
  actions,
}: {
  address: RemoteAgentAddress;
  actions: AddressActions;
}) {
  const [draft, setDraft] = useState<string | null>(null);
  const [refusal, setRefusal] = useState<string | null>(null);
  const openEdit = (text: string | null) => {
    setRefusal(null);
    setDraft(text);
  };
  // The focus goes back to `Edit` when the field closes.
  const edit = useRef<HTMLButtonElement>(null);
  const edited = useRef(false);
  useEffect(() => {
    if (draft !== null) edited.current = true;
    else if (edited.current) {
      edited.current = false;
      edit.current?.focus();
    }
  }, [draft]);
  const trusted = address.trust === "trusted";
  const state = addressState(address);
  return (
    <li
      className="remote-address"
      data-testid="remote-address"
      data-address={address.id}
      aria-label={address.url}
    >
      <div className="remote-address__head">
        {draft === null ? (
          <span className="remote-address__url">{address.url}</span>
        ) : (
          <form
            className="remote-address__edit"
            onSubmit={(event) => {
              event.preventDefault();
              setRefusal(null);
              void actions
                .onEdit(draft.trim(), setRefusal)
                .then((saved) => saved && setDraft(null));
            }}
          >
            <input
              className="input input--sm input--mono"
              aria-label="Address"
              autoFocus
              value={draft}
              onChange={(event) => setDraft(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Escape") {
                  event.stopPropagation();
                  openEdit(null);
                }
              }}
            />
            <button type="submit" className="btn btn--default btn--sm" disabled={!draft.trim()}>
              Save
            </button>
            <button type="button" className="btn btn--ghost btn--sm" onClick={() => openEdit(null)}>
              Cancel
            </button>
          </form>
        )}
        <span className="remote-address__marks">
          {isPlainRemote(address.url) && <span className="badge badge--warn">Not encrypted</span>}
          <span className={`badge ${state.tone}`} role="status">
            {state.text}
          </span>
        </span>
      </div>
      {refusal && (
        <p className="remote-conversation__error" role="alert">
          {refusal}
        </p>
      )}
      {draft !== null && address.hasToken && (
        <p className="remote-agent__reason">A new address removes the stored token.</p>
      )}
      {draft !== null && isPlainRemote(draft) && <PlainHttpWarning />}
      <div className="remote-address__actions">
        {!trusted && (
          <button
            type="button"
            className="btn btn--default btn--sm"
            onClick={(event) => actions.onTrust(address.origin, null, event.currentTarget)}
          >
            Trust…
          </button>
        )}
        {trusted && (
          <button
            type="button"
            className="btn btn--default btn--sm"
            onClick={(event) => actions.onToken(event.currentTarget)}
          >
            {address.hasToken ? "Change token" : "Set token"}
          </button>
        )}
        {draft === null && (
          <button
            ref={edit}
            type="button"
            className="btn btn--ghost btn--sm"
            onClick={() => openEdit(address.url)}
          >
            Edit
          </button>
        )}
        <button
          type="button"
          className="btn btn--ghost btn--sm"
          onClick={(event) => actions.onRemove(event.currentTarget)}
        >
          Remove
        </button>
      </div>
      {address.agents.length > 0 && (
        <>
          <p className="remote-address__subhead">Work</p>
          <ul className="remote-address__agents" aria-label={`Agents of ${address.url}`}>
            {address.agents.map((agent) => (
              <AgentRow key={agent.key} agent={agent} trusted={trusted} actions={actions} />
            ))}
          </ul>
        </>
      )}
      {address.conversations.length > 0 && (
        <>
          <p className="remote-address__subhead">Conversations</p>
          <ul className="remote-address__agents" aria-label={`Conversations of ${address.url}`}>
            {address.conversations.map((conversation) => (
              <RemoteConversationRow
                key={conversation.cardKey}
                conversation={conversation}
                addressError={address.error}
                actions={actions}
              />
            ))}
          </ul>
        </>
      )}
    </li>
  );
}
