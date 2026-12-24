/**
 * Global settings → **Compute** (RXU-FR-SECT, RXU-FR-CONS).
 *
 * The compute providers of remote implementation runs, the VMs the application
 * holds, and the VMs at a vendor with no record. Every change applies at once,
 * so the section holds no dirty state.
 */
import { useCallback, useEffect, useRef, useState } from "react";

import * as api from "../../api";
import { logWarn } from "../../logging";
import type {
  ComputeProvider,
  ComputeProviderInput,
  KindFacts,
  OrphanMachine,
  ProviderKind,
} from "../../types/compute";
import { computeErrorCode, computeErrorMessage, NO_LOCAL_ISOLATION } from "./computeText";
import { MachineList } from "./MachineList";
import { ProviderForm } from "./ProviderForm";
import { ProviderRow } from "./ProviderRow";
import { useComputeChanged, useComputeMachines } from "./useComputeData";

type Editing = { kind: ProviderKind; provider?: ComputeProvider } | null;

export function ComputeSettings() {
  const [providers, setProviders] = useState<ComputeProvider[] | null>(null);
  const [kinds, setKinds] = useState<KindFacts[]>([]);
  const [orphans, setOrphans] = useState<OrphanMachine[]>([]);
  const [editing, setEditing] = useState<Editing>(null);
  const [saving, setSaving] = useState(false);
  const [formError, setFormError] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [machines, reloadMachines] = useComputeMachines(true);
  /** The button that opened the form that just closed. */
  const returnTo = useRef<string | null>(null);
  const focusReturn = (key: string) => (button: HTMLButtonElement | null) => {
    if (button && returnTo.current === key) {
      returnTo.current = null;
      button.focus();
    }
  };

  const refused = useCallback((action: string, reason: unknown) => {
    logWarn(["frontend", "remote"], "compute settings action refused", {
      action,
      code: computeErrorCode(reason),
    });
    setError(computeErrorMessage(reason));
  }, []);

  const reload = useCallback(() => {
    api
      .listComputeProviders()
      .then((loaded) => setProviders(loaded))
      .catch((reason) => refused("list_providers", reason));
  }, [refused]);

  const scan = useCallback(() => {
    api
      .listOrphanMachines()
      .then((found) => setOrphans(found))
      .catch((reason) => refused("list_orphans", reason));
  }, [refused]);

  useEffect(() => {
    reload();
    scan();
    api
      .listComputeKinds()
      .then((loaded) => setKinds(loaded))
      .catch((reason) => refused("list_kinds", reason));
  }, [reload, scan, refused]);
  useComputeChanged(reload);

  const save = async (input: ComputeProviderInput) => {
    setSaving(true);
    setFormError(null);
    try {
      await api.saveComputeProvider(input);
      open(null);
      reload();
    } catch (reason) {
      logWarn(["frontend", "remote"], "compute provider not saved", {
        code: computeErrorCode(reason),
      });
      setFormError(computeErrorMessage(reason));
    } finally {
      setSaving(false);
    }
  };

  const open = (next: Editing) => {
    if (!next && editing) {
      returnTo.current = editing.provider?.id ?? editing.kind;
    }
    setFormError(null);
    setEditing(next);
  };

  const act = async (action: string, work: () => Promise<void>) => {
    setError(null);
    try {
      await work();
    } catch (reason) {
      refused(action, reason);
    }
    reloadMachines();
    scan();
  };

  const facts = kinds.find(({ kind }) => kind === editing?.kind);

  return (
    <div className="compute">
      <p className="t-p">
        The machines that implementation runs can use besides the computer that holds the project.
        Each project chooses its own in Project settings, in the Execution section.
      </p>
      <p className="t-ui-xs">{NO_LOCAL_ISOLATION}</p>
      {error && (
        <p className="docker-alert" role="alert">
          {error}
        </p>
      )}
      {providers === null ? (
        <p className="t-ui-xs">Reading the compute providers…</p>
      ) : (
        <ul className="compute-list">
          {providers.map((provider) => (
            <ProviderRow
              key={provider.id}
              provider={provider}
              onEdit={() => open({ kind: provider.kind, provider })}
              onChanged={reload}
              editRef={focusReturn(provider.id)}
            />
          ))}
        </ul>
      )}
      {/* The form of a vendor starts with the facts of the vendor. */}
      {editing && (editing.kind === "ssh" || facts) ? (
        <ProviderForm
          key={editing.provider?.id ?? editing.kind}
          kind={editing.kind}
          provider={editing.provider}
          facts={facts}
          busy={saving}
          error={formError}
          jumpHosts={providers?.filter((provider) => provider.kind === "ssh")}
          onSubmit={(input) => void save(input)}
          onCancel={() => open(null)}
        />
      ) : (
        <div className="docker-actions">
          <button
            type="button"
            ref={focusReturn("ssh")}
            className="btn btn--default"
            onClick={() => open({ kind: "ssh" })}
          >
            Add SSH host
          </button>
          <button
            type="button"
            ref={focusReturn("hetzner")}
            className="btn btn--default"
            onClick={() => open({ kind: "hetzner" })}
          >
            Add Hetzner
          </button>
          <button
            type="button"
            ref={focusReturn("aws")}
            className="btn btn--default"
            onClick={() => open({ kind: "aws" })}
          >
            Add AWS
          </button>
        </div>
      )}
      <MachineList
        machines={machines}
        orphans={orphans}
        onCheck={() => act("check_machines", async () => void (await api.checkComputeMachines()))}
        onDestroy={(machine) =>
          act("destroy_machine", () => api.destroyComputeMachine(machine.id))
        }
        onForget={(machine) =>
          act("forget_machine", () => api.forgetComputeMachine(machine.id))
        }
        onDestroyOrphan={(orphan) =>
          act("destroy_orphan", () =>
            api.destroyOrphanMachine(orphan.providerId, orphan.vendorId),
          )
        }
      />
    </div>
  );
}
