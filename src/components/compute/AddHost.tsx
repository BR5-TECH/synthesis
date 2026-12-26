/**
 * Add a computer of the author as an executor
 * (`../../../specifications/ui/RXU-remote-execution-ui.md` RXU-FR-VHTN): the
 * choice in the host list saves the host and tests it.
 */
import { useEffect, useMemo, useRef, useState, type FormEvent } from "react";

import * as api from "../../api";
import { isFocusLost } from "../../hooks/lostFocus";
import { logWarn } from "../../logging";
import { useWindowHost } from "../../state/windowHost";
import type { ComputeProvider } from "../../types/compute";
import { HostList, useHostPick } from "../hosts/HostList";
import type { HostChoice, HostRow, HostSources } from "../hosts/hostModel";
import { computeErrorCode, computeErrorMessage } from "./computeText";
import { initialInput } from "./formFields";
import { CheckedProvider } from "./ProviderCheck";

interface AddHostProps {
  providers: readonly ComputeProvider[];
  /** The hosts that the list of the caller has already. */
  held: ReadonlySet<string>;
  /** A rejection shows here, and the host stays saved. */
  onAdded: (provider: ComputeProvider) => Promise<void>;
  onCancel: () => void;
}

export function AddHost({ providers, held, onAdded, onCancel }: AddHostProps) {
  const from = useWindowHost();
  const [others, setOthers] = useState<Omit<HostSources, "saved"> | null>(null);
  const sources = useMemo<HostSources>(
    () => ({
      saved: providers.filter((one) => one.kind === "ssh"),
      config: others?.config ?? [],
      tailnet: others?.tailnet ?? null,
    }),
    [providers, others],
  );
  const taken = (row: HostRow) =>
    row.choice.kind === "saved" && held.has(row.choice.id) ? "In the list already" : null;
  const pick = useHostPick(sources, taken);
  const [chosen, setChosen] = useState<ComputeProvider | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const refuse = (action: string, reason: unknown) => {
    logWarn(["frontend", "remote"], "a host was not added", {
      action,
      code: computeErrorCode(reason),
    });
    setError(computeErrorMessage(reason));
  };

  useEffect(() => {
    let live = true;
    void api
      .listHostSources()
      .then((found) => {
        if (live) setOthers({ config: found.config, tailnet: found.tailscale });
      })
      .catch((reason: unknown) => {
        logWarn(["frontend", "remote"], "the hosts of this computer could not be read", {
          code: computeErrorCode(reason),
        });
        if (live) setOthers({ config: [], tailnet: null });
      });
    return () => {
      live = false;
    };
  }, []);

  // The flow opened before the hosts were read, so the focus waits on a button of it.
  const form = useRef<HTMLFormElement>(null);
  const isRead = others !== null;
  useEffect(() => {
    const own = form.current;
    if (!isRead || !own) return;
    const flow = own.closest("section") ?? own;
    if (!isFocusLost(own) && !flow.contains(document.activeElement)) return;
    (own.querySelector<HTMLElement>("input:checked") ?? own.querySelector("input"))?.focus();
  }, [isRead]);

  // The list was longer than the test, so the test can stand above the window.
  const step = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (chosen) step.current?.scrollIntoView?.({ block: "center" });
  }, [chosen]);

  const save = async (choice: HostChoice): Promise<ComputeProvider> => {
    if (choice.kind === "config") return api.saveSshConfigHost(choice.alias);
    if (choice.kind === "new")
      return api.saveComputeProvider({ ...initialInput("ssh"), ...choice.input });
    const saved = providers.find((one) => choice.kind === "saved" && one.id === choice.id);
    if (!saved) throw new Error("provider_missing: This host does not exist any more.");
    return saved;
  };

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (busy || !pick.choice) return;
    setBusy(true);
    setError(null);
    try {
      setChosen(await save(pick.choice));
    } catch (reason) {
      refuse("save", reason);
    } finally {
      setBusy(false);
    }
  };
  const finish = (provider: ComputeProvider) =>
    void onAdded(provider).catch((reason: unknown) => refuse("add", reason));

  const cancel = (
    <button type="button" className="btn btn--ghost" onClick={onCancel}>
      Cancel
    </button>
  );
  const problem = error && (
    <p className="docker-alert" role="alert">
      {error}
    </p>
  );
  if (chosen) {
    return (
      <div ref={step} className="add-machine__step">
        <CheckedProvider provider={chosen} onReady={finish} />
        {problem}
        <div className="docker-actions">
          {cancel}
          {error && (
            <button type="button" className="btn btn--primary" onClick={() => finish(chosen)}>
              Try again
            </button>
          )}
        </div>
      </div>
    );
  }
  return (
    <form ref={form} className="add-machine__step" onSubmit={(event) => void submit(event)}>
      {others ? (
        <HostList pick={pick} sources={sources} taken={taken} from={from} />
      ) : (
        <p className="env-note" role="status">
          Looking for your hosts…
        </p>
      )}
      {problem}
      <div className="docker-actions">
        {cancel}
        <button type="submit" className="btn btn--primary" disabled={!pick.choice || busy}>
          {pick.choice ? `Use ${pick.choice.name}` : "Use this host"}
        </button>
      </div>
    </form>
  );
}
