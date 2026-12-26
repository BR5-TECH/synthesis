/**
 * The step that chooses a computer and connects to it
 * (`../../../specifications/ui/RNU-remote-environments-ui.md` RNU-FR-PUXI,
 * RNU-FR-ADDS, RNU-FR-FRST).
 */
import { useEffect, useMemo, useRef, useState, type FormEvent, type ReactNode } from "react";

import * as api from "../../api";
import { logWarn } from "../../logging";
import type { ConnectInput, Environment, TailscaleComputers } from "../../types";
import { HostList, useHostPick } from "../hosts/HostList";
import type { HostChoice, HostSources } from "../hosts/hostModel";
import { codeOf } from "./environmentText";
import { CopyOptions, copyText, type CopyChoice } from "./FirstSetup";

const NOTHING: HostSources = { saved: [], config: [], tailnet: null };

/** The hosts that this laptop knows. */
export function useLaptopHosts(): [HostSources, boolean] {
  const [hosts, setHosts] = useState<HostSources>(NOTHING);
  const [tailnet, setTailnet] = useState<TailscaleComputers | null>(null);
  const [read, setRead] = useState(false);
  useEffect(() => {
    let live = true;
    const settled = <T,>(list: Promise<T[]>, what: string) =>
      list.then(
        (found) => found ?? [],
        (reason: unknown) => {
          logWarn(["frontend"], "the ssh hosts could not be read", { what, code: codeOf(reason) });
          return [];
        },
      );
    void Promise.all([
      settled(api.listLaptopSshHosts(), "saved"),
      settled(api.listSshConfigHosts(), "config"),
    ]).then(([saved, config]) => {
      if (!live) return;
      setHosts({ saved, config, tailnet: null });
      setRead(true);
    });
    // It asks another program, so the list does not wait for it.
    void api
      .listTailscaleComputers()
      .then((found) => live && setTailnet(found ?? null))
      .catch(() => {});
    return () => {
      live = false;
    };
  }, []);
  return [useMemo(() => ({ ...hosts, tailnet }), [hosts, tailnet]), read];
}

/** How to reach a host of the list. This computer is no host. */
export function inputOf(choice: HostChoice): ConnectInput {
  switch (choice.kind) {
    case "saved":
      return { sshHost: choice.id };
    case "config":
      return { configHost: choice.alias };
    case "new":
      return { newHost: choice.input };
    case "environment":
      return { environment: choice.id };
    case "laptop":
      return {};
  }
}

interface ConnectHostProps {
  /** What stands above the hosts. */
  children?: ReactNode;
  environments: readonly Environment[];
  copy: CopyChoice;
  /** `sawCopy`: the author read what the connection copies. */
  onConnect: (input: ConnectInput, name: string, sawCopy: boolean) => void;
  onPair: () => void;
  onBack: (() => void) | null;
}

export function ConnectHost({ children, environments, copy, onConnect, onPair, onBack }: ConnectHostProps) {
  const [sources, read] = useLaptopHosts();
  const pick = useHostPick(sources);
  const [changing, setChanging] = useState(false);
  const { choice } = pick;
  // A host whose environment has a record got its settings before.
  const isNew =
    choice?.kind !== "saved" || !environments.some((one) => one.sshHost === choice.id);

  // The dialog opened before the hosts were read. Nothing outside it has the focus.
  const form = useRef<HTMLFormElement>(null);
  useEffect(() => {
    const own = form.current;
    if (!read || !own || own.contains(document.activeElement)) return;
    (own.querySelector<HTMLElement>("input:checked") ?? own.querySelector("input"))?.focus();
  }, [read]);

  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (choice) onConnect(inputOf(choice), choice.name, isNew);
  };
  return (
    <form ref={form} className="env-dialog__form" onSubmit={submit}>
      <div className="modal__body env-dialog__scroll move-body">
        {children}
        {changing && isNew ? (
          <CopyOptions choice={copy} />
        ) : (
          read && (
            <HostList
              pick={pick}
              sources={sources}
              from={null}
              actions={
                <button type="button" className="btn btn--ghost btn--sm" onClick={onPair}>
                  Pairing code…
                </button>
              }
            />
          )
        )}
      </div>
      {isNew && (
        <div className="env-consent">
          <p className="env-note">
            Synthesis installs its service in <code>~/.synthesis-host</code> on the host, and{" "}
            {copyText(copy, " where the host has none")}.
          </p>
          <button
            type="button"
            className="btn btn--ghost btn--sm"
            aria-expanded={changing}
            onClick={() => setChanging((prev) => !prev)}
          >
            {changing ? "Back to the hosts" : "Change…"}
          </button>
        </div>
      )}
      <div className="modal__actions">
        {onBack && (
          <button type="button" className="btn btn--ghost btn--sm" onClick={onBack}>
            Back
          </button>
        )}
        <button type="submit" className="btn btn--primary btn--sm" disabled={!choice}>
          Connect
        </button>
      </div>
    </form>
  );
}
