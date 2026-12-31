/**
 * Project settings → **Remote agents**, the group of the agents that Synthesis
 * calls (`RAS-remote-agents-settings.md`): the addresses of the project, what this computer trusts, the tokens, and the
 * settings of each agent. Each action writes at once.
 */
import { useCallback, useEffect, useRef, useState } from "react";

import * as api from "../api";
import { logError, logInfo, logWarn } from "../logging";
import { isPlainRemote } from "../plainHttp";
import type { RemoteAgentAddress } from "../types";
import { RemoteAgentAddressBlock, type AddressActions } from "./RemoteAgentAddressBlock";
import {
  PlainHttpWarning,
  RemoteTokenDialog,
  RemoveAddressDialog,
  TrustAddressDialog,
} from "./RemoteAgentDialogs";
import { commandError, EMPTY_TEXT } from "./remoteAgentsText";
import { SettingsCard, SettingsError, SettingsRow } from "./settings/SettingsRow";

type Dialog =
  | { kind: "trust"; id: string; host: string; origin: string | null; opener: HTMLElement }
  | { kind: "token" | "remove"; id: string; opener: HTMLElement };

export function RemoteAgentsSettings() {
  const [addresses, setAddresses] = useState<RemoteAgentAddress[] | null>(null);
  const [url, setUrl] = useState("");
  const [token, setToken] = useState("");
  const [adding, setAdding] = useState(false);
  const [addError, setAddError] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [dialog, setDialog] = useState<Dialog | null>(null);
  // A list that was asked before a later one does not replace it.
  const asked = useRef(0);
  const shown = useRef(0);
  const field = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLUListElement>(null);
  // The address whose dialog removed the button that opened it.
  const refocus = useRef<string | null>(null);

  const take = useCallback(async (request: Promise<RemoteAgentAddress[]>) => {
    const mine = ++asked.current;
    const list = await request;
    if (mine < shown.current) return;
    shown.current = mine;
    setAddresses(list);
  }, []);

  const load = useCallback(() => {
    take(api.listRemoteAgentAddresses()).catch((e: unknown) => {
      setError(commandError(String(e)));
      logError(["frontend"], "remote agents not listed", { error: String(e) });
    });
  }, [take]);

  useEffect(() => {
    load();
    let stop: (() => void) | undefined;
    let gone = false;
    api
      .onRemoteAgentsChanged(load)
      .then((unlisten) => {
        if (gone) unlisten();
        else stop = unlisten;
      })
      .catch((e: unknown) =>
        logWarn(["frontend"], "remote agents events are not available", { error: String(e) }),
      );
    return () => {
      gone = true;
      stop?.();
    };
  }, [load]);

  // The focus goes to the block of the address, or to the add field when the
  // block is gone.
  useEffect(() => {
    if (refocus.current === null || document.activeElement !== document.body) return;
    const blocks = [...(list.current?.children ?? [])] as HTMLElement[];
    const block = blocks.find((item) => item.dataset.address === refocus.current);
    refocus.current = null;
    (block?.querySelector<HTMLElement>("button") ?? field.current)?.focus();
  }, [addresses]);

  /** RAS-FR-QWLC: a failed command shows its error and changes no row. */
  const run = useCallback(
    async (
      operation: string,
      command: () => Promise<RemoteAgentAddress[]>,
      refused: (text: string) => void = setError,
    ) => {
      setError(null);
      try {
        await take(command());
        logInfo(["frontend"], "remote agents changed", { operation });
        return true;
      } catch (e) {
        refused(commandError(String(e)));
        logError(["frontend"], "remote agent command failed", { operation, error: String(e) });
        return false;
      }
    },
    [take],
  );

  const add = async () => {
    setAddError(null);
    setAdding(true);
    const command = () => api.addRemoteAgentAddress(url.trim(), token.trim() || null);
    if (await run("add", command, setAddError)) {
      setUrl("");
      setToken("");
    }
    setAdding(false);
    // The button was disabled during the add, so it lost the focus.
    field.current?.focus();
  };

  const actionsOf = (address: RemoteAgentAddress): AddressActions => ({
    onTrust: (host, origin, opener) =>
      setDialog({ kind: "trust", id: address.id, host, origin, opener }),
    onToken: (opener) => setDialog({ kind: "token", id: address.id, opener }),
    onRemove: (opener) => setDialog({ kind: "remove", id: address.id, opener }),
    onEdit: (next, refused) =>
      run("edit", () => api.updateRemoteAgentAddress(address.id, next), refused),
    onSetting: (agent, enabled, approval) =>
      void run("setting", () =>
        api.setRemoteAgentSetting(address.id, agent.key, enabled, approval),
      ),
    onSave: (conversation, setting, refused) =>
      run(
        "conversation",
        () => api.setRemoteConversation(address.id, conversation.cardKey, setting),
        refused,
      ),
    onAccept: (conversation, refused) =>
      void run(
        "accept_level",
        () =>
          api.acceptRemoteConversationLevel(address.id, conversation.cardKey, conversation.level),
        refused,
      ),
  });

  const target = dialog && addresses?.find((address) => address.id === dialog.id);
  const close = () => setDialog(null);
  const finish = (operation: string, command: () => Promise<RemoteAgentAddress[]>) => {
    refocus.current = operation === "trust" || operation === "remove" ? (target?.id ?? null) : null;
    close();
    void run(operation, command).then((done) => {
      if (!done) refocus.current = null;
    });
  };

  return (
    <div className="remote-agents" data-testid="remote-agents-settings">
      <SettingsCard>
        <SettingsRow
          setting="project/remote-agents:address"
          htmlFor="remote-agent-url"
          wide
          below={addError && <SettingsError testId="remote-agents-add-error">{addError}</SettingsError>}
        >
          <form
            className="remote-add"
            onSubmit={(event) => {
              event.preventDefault();
              if (url.trim() && !adding) void add();
            }}
          >
            <input
              ref={field}
              id="remote-agent-url"
              className="input input--mono"
              placeholder="https://gateway.example.com/catalog"
              spellCheck={false}
              readOnly={adding}
              value={url}
              onChange={(event) => setUrl(event.target.value)}
            />
            {isPlainRemote(url) && <PlainHttpWarning />}
            <label className="remote-add__label" htmlFor="remote-agent-token">
              Token (optional)
            </label>
            <div className="set-field">
              <input
                id="remote-agent-token"
                className="input input--mono"
                type="password"
                autoComplete="off"
                aria-describedby="remote-agent-token-note"
                readOnly={adding}
                value={token}
                onChange={(event) => setToken(event.target.value)}
              />
              <button type="submit" className="btn btn--default" disabled={!url.trim() || adding}>
                Add address
              </button>
            </div>
            <p id="remote-agent-token-note" className="remote-add__note">
              Sent as a bearer token. It stays on this computer.
            </p>
          </form>
        </SettingsRow>
      </SettingsCard>

      {error && <SettingsError testId="remote-agents-error">{error}</SettingsError>}
      {addresses?.length === 0 && <p className="t-ui-sm t-muted">{EMPTY_TEXT}</p>}
      {!!addresses?.length && (
        <div className="remote-agents__head">
          <h4 className="remote-agents__title">Addresses</h4>
          <button
            type="button"
            className="btn btn--ghost btn--sm"
            onClick={() => void run("refresh", api.refreshRemoteAgents)}
          >
            Refresh
          </button>
        </div>
      )}
      {!!addresses?.length && (
        <ul ref={list} className="remote-agents__list">
          {addresses.map((address) => (
            <RemoteAgentAddressBlock
              key={address.id}
              address={address}
              actions={actionsOf(address)}
            />
          ))}
        </ul>
      )}

      {target && dialog.kind === "trust" && (
        <TrustAddressDialog
          address={target}
          host={dialog.host}
          returnFocus={dialog.opener}
          onClose={close}
          onTrust={() =>
            finish("trust", () =>
              api.trustRemoteAgentAddress(target.id, target.url, dialog.origin),
            )
          }
        />
      )}
      {target && dialog.kind === "token" && (
        <RemoteTokenDialog
          address={target}
          returnFocus={dialog.opener}
          onClose={close}
          onSave={(token) => finish("set_token", () => api.setRemoteAgentToken(target.id, token))}
          onClear={() => finish("clear_token", () => api.clearRemoteAgentToken(target.id))}
        />
      )}
      {target && dialog.kind === "remove" && (
        <RemoveAddressDialog
          address={target}
          returnFocus={dialog.opener}
          onClose={close}
          onRemove={() => finish("remove", () => api.removeRemoteAgentAddress(target.id))}
        />
      )}
    </div>
  );
}
