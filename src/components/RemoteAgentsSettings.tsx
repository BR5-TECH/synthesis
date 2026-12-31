/**
 * Project settings → **Remote agents** (`RAS-remote-agents-settings.md`): the
 * addresses of the project, what this computer trusts, the tokens, and the
 * settings of each agent. Each action writes at once.
 */
import { useCallback, useEffect, useRef, useState } from "react";

import * as api from "../api";
import { logError, logInfo } from "../logging";
import type { RemoteAgentAddress } from "../types";
import { RemoteAgentAddressBlock, type AddressActions } from "./RemoteAgentAddressBlock";
import { RemoteTokenDialog, RemoveAddressDialog, TrustAddressDialog } from "./RemoteAgentDialogs";
import { commandError, EMPTY_TEXT } from "./remoteAgentsText";
import { SettingsCard, SettingsError, SettingsRow } from "./settings/SettingsRow";

type Dialog =
  | { kind: "trust"; id: string; host: string; origin: string | null; opener: HTMLElement }
  | { kind: "token" | "remove"; id: string; opener: HTMLElement };

export function RemoteAgentsSettings() {
  const [addresses, setAddresses] = useState<RemoteAgentAddress[] | null>(null);
  const [url, setUrl] = useState("");
  const [addError, setAddError] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [dialog, setDialog] = useState<Dialog | null>(null);
  // A list that was asked before a later one does not replace it.
  const asked = useRef(0);
  const shown = useRef(0);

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
    void api.onRemoteAgentsChanged(load).then((unlisten) => {
      if (gone) unlisten();
      else stop = unlisten;
    });
    return () => {
      gone = true;
      stop?.();
    };
  }, [load]);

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
    if (await run("add", () => api.addRemoteAgentAddress(url.trim()), setAddError)) setUrl("");
  };

  const actionsOf = (address: RemoteAgentAddress): AddressActions => ({
    onTrust: (host, origin, opener) =>
      setDialog({ kind: "trust", id: address.id, host, origin, opener }),
    onToken: (opener) => setDialog({ kind: "token", id: address.id, opener }),
    onRemove: (opener) => setDialog({ kind: "remove", id: address.id, opener }),
    onEdit: (next) => run("edit", () => api.updateRemoteAgentAddress(address.id, next)),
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
    close();
    void run(operation, command);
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
            className="set-field"
            onSubmit={(event) => {
              event.preventDefault();
              if (url.trim()) void add();
            }}
          >
            <input
              id="remote-agent-url"
              className="input input--mono"
              placeholder="https://gateway.example.com/catalog"
              value={url}
              onChange={(event) => setUrl(event.target.value)}
            />
            <button type="submit" className="btn btn--default" disabled={!url.trim()}>
              Add address
            </button>
            <button
              type="button"
              className="btn btn--ghost"
              disabled={!addresses?.length}
              onClick={() => void run("refresh", api.refreshRemoteAgents)}
            >
              Refresh
            </button>
          </form>
        </SettingsRow>
      </SettingsCard>

      {error && <SettingsError testId="remote-agents-error">{error}</SettingsError>}
      {addresses?.length === 0 && <p className="t-ui-sm t-muted">{EMPTY_TEXT}</p>}
      {!!addresses?.length && (
        <ul className="remote-agents__list">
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
