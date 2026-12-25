/**
 * **Add a machine** (`../../../specifications/ui/RXU-remote-execution-ui.md`
 * RXU-FR-ACQN, RXU-FR-LDWS): one flow for each kind, in the Compute section, in
 * the Execution section, and over the start dialog.
 */
import { useEffect, useRef, useState } from "react";

import * as api from "../../api";
import { modalFocusables } from "../../hooks/useModalFocus";
import { logWarn } from "../../logging";
import { useWindowHost } from "../../state/windowHost";
import type {
  ComputeProvider,
  ExecutorPoolState,
  KindFacts,
  ProviderKind,
} from "../../types/compute";
import { AddHost } from "./AddHost";
import { AddVms } from "./AddVms";
import {
  computeErrorCode,
  computeErrorMessage,
  KIND_LABELS,
  ownMachineReason,
} from "./computeText";

const KINDS: readonly [ProviderKind, string, string][] = [
  [
    "ssh",
    "A computer that you have",
    "Runs work on a host that you reach over SSH or Tailscale. It costs nothing more.",
  ],
  [
    "hetzner",
    "Hetzner",
    "Synthesis makes a cloud server for a run and destroys it after it. You pay by the hour, with your own token.",
  ],
  [
    "aws",
    "AWS",
    "Synthesis makes an EC2 instance for a run and terminates it after it. You sign in with IAM Identity Center.",
  ],
];

interface AddMachineProps {
  /** The machine also goes into the pool of the project of this window. */
  project?: boolean;
  /** The flow ended. `pool` is the new pool of the project. */
  onAdded: (provider: ComputeProvider, pool: ExecutorPoolState | null) => void;
  onCancel: () => void;
}

/** The provider goes to the end of the pool as it is now. */
async function addToPool(id: string): Promise<ExecutorPoolState> {
  const { pool, executors, ...rest } = await api.loadExecutorPool();
  if (pool.executors.some((member) => member.providerId === id))
    return { pool, executors, ...rest };
  return api.saveExecutorPool({ ...pool, executors: [...pool.executors, { providerId: id }] });
}

interface Known {
  providers: ComputeProvider[];
  kinds: KindFacts[];
  pool: ExecutorPoolState | null;
}

export function AddMachine({ project = false, onAdded, onCancel }: AddMachineProps) {
  const host = useWindowHost();
  const [known, setKnown] = useState<Known | null>(null);
  const [kind, setKind] = useState<ProviderKind | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let live = true;
    void Promise.all([
      api.listComputeProviders(),
      api.listComputeKinds(),
      project ? api.loadExecutorPool() : null,
    ])
      .then(([providers, kinds, pool]) => {
        if (live) setKnown({ providers, kinds, pool });
      })
      .catch((reason: unknown) => {
        logWarn(["frontend", "remote"], "the add flow could not be read", {
          code: computeErrorCode(reason),
        });
        if (live) setError(computeErrorMessage(reason));
      });
    return () => {
      live = false;
    };
  }, [project]);

  // The button that opened the step goes away with it.
  const flow = useRef<HTMLElement>(null);
  const isRead = known !== null;
  useEffect(() => {
    if (!isRead) return;
    // WebKit gives the focus of a clicked button to the row around it.
    if (!flow.current?.contains(document.activeElement)) modalFocusables(flow.current)[0]?.focus();
    flow.current?.scrollIntoView?.({ block: "nearest" });
  }, [kind, isRead]);

  const add = async (provider: ComputeProvider) =>
    onAdded(provider, project ? await addToPool(provider.id) : null);

  const title = kind ? (KINDS.find(([one]) => one === kind)?.[1] ?? "") : "";
  const reason = known?.pool && ownMachineReason(known.pool, host);
  const facts = known?.kinds.find((one) => one.kind === kind);
  /** The vendors that the author set up before, and that this project does not use. */
  const ready = known?.pool?.available.filter((one) => one.provisions) ?? [];
  const held = new Set(
    known?.pool
      ? known.pool.pool.executors.flatMap((member) => member.providerId ?? [])
      : known?.providers.map((one) => one.id),
  );
  const cancel = (
    <div className="docker-actions">
      <button type="button" className="btn btn--ghost" onClick={onCancel}>
        {reason ? "Close" : "Cancel"}
      </button>
    </div>
  );

  return (
    <section ref={flow} className="add-machine" aria-label="Add a machine">
      {title && (
        <div className="add-machine__head">
          <h3 className="env-heading">{title}</h3>
          <button type="button" className="btn btn--ghost btn--sm" onClick={() => setKind(null)}>
            Another kind
          </button>
        </div>
      )}
      {error && (
        <p className="docker-alert" role="alert">
          {error}
        </p>
      )}
      {!known && !error && (
        <p className="env-note" role="status">
          Reading your machines…
        </p>
      )}
      {!known || reason ? (
        <>
          {reason && <p className="env-lead">{reason}</p>}
          {cancel}
        </>
      ) : kind === "ssh" ? (
        <AddHost providers={known.providers} held={held} onAdded={add} onCancel={onCancel} />
      ) : facts ? (
        <AddVms facts={facts} providers={known.providers} onAdded={add} onCancel={onCancel} />
      ) : (
        <>
          {ready.length > 0 && (
            <>
              <h3 className="env-heading">Set up before</h3>
              <ul className="env-list">
                {ready.map((provider) => (
                  <li key={provider.id}>
                    <span className="env-list__what">
                      <span className="env-list__name">{provider.label}</span>
                      <span className="env-list__state">{KIND_LABELS[provider.kind]}</span>
                    </span>
                    <button
                      type="button"
                      className="btn btn--default btn--sm"
                      aria-label={`Add ${provider.label}`}
                      onClick={() =>
                        void add(provider).catch((why: unknown) =>
                          setError(computeErrorMessage(why)),
                        )
                      }
                    >
                      Add
                    </button>
                  </li>
                ))}
              </ul>
              <h3 className="env-heading">New</h3>
            </>
          )}
          <ul className="env-list">
            {KINDS.map(([one, name, note]) => (
              <li key={one}>
                <span className="env-list__what">
                  <span className="env-list__name">{name}</span>
                  <span className="env-list__state">{note}</span>
                </span>
                <button
                  type="button"
                  className="btn btn--default btn--sm"
                  aria-label={`Choose ${name}`}
                  onClick={() => setKind(one)}
                >
                  Choose
                </button>
              </li>
            ))}
          </ul>
          {cancel}
        </>
      )}
    </section>
  );
}
