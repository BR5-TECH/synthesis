/**
 * Global settings → **Compute** (RXU-FR-SECT, RXU-FR-CONS, RXU-FR-ACQN).
 *
 * The compute providers of remote implementation runs, the VMs the application
 * holds, and the VMs at a vendor with no record. Every change applies at once,
 * so the section holds no dirty state.
 */
import { useCallback, useEffect, useId, useRef, useState } from "react";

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
import { SettingsCard, SettingsRow } from "../settings/SettingsRow";
import { AddMachine } from "./AddMachine";
import { MachineKinds } from "./MachineKinds";
import { MachineList } from "./MachineList";
import { ProviderForm } from "./ProviderForm";
import { ProviderRow } from "./ProviderRow";
import { useComputeChanged, useComputeMachines } from "./useComputeData";

/** RXU-FR-XJOD: a surface that shows a failure asks for the form of its provider. */
export interface ProviderEditRequest {
  providerId: string;
  nonce: number;
}

interface ComputeSettingsProps {
  editRequest?: ProviderEditRequest | null;
  /** Called one time, so that a later visit does not open the form again. */
  onEditRequestHandled?: () => void;
}

export function ComputeSettings({ editRequest, onEditRequestHandled }: ComputeSettingsProps) {
  const [providers, setProviders] = useState<ComputeProvider[] | null>(null);
  const [kinds, setKinds] = useState<KindFacts[]>([]);
  const [orphans, setOrphans] = useState<OrphanMachine[]>([]);
  const [editing, setEditing] = useState<ComputeProvider | null>(null);
  const [adding, setAdding] = useState<ProviderKind | null>(null);
  /** The kind whose flow just closed. */
  const [closed, setClosed] = useState<ProviderKind | null>(null);
  const labelId = useId();
  const [said, setSaid] = useState("");
  const [saving, setSaving] = useState(false);
  const [formError, setFormError] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [machines, reloadMachines] = useComputeMachines(true);
  /** The provider whose form just closed. */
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

  /** The last read. The answer of an earlier one does not replace a newer one. */
  const latest = useRef(0);
  const reload = useCallback(() => {
    const turn = ++latest.current;
    api
      .listComputeProviders()
      .then((loaded) => {
        if (turn === latest.current) setProviders(loaded);
      })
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

  const open = (next: ComputeProvider | null) => {
    if (!next && editing) returnTo.current = editing.id;
    setFormError(null);
    setEditing(next);
    setAdding(null);
    setClosed(null);
  };
  const closeFlow = (sentence: string) => {
    setClosed(adding);
    setAdding(null);
    setSaid(sentence);
  };

  useEffect(() => {
    if (!editRequest || !providers) return;
    onEditRequestHandled?.();
    const wanted = providers.find((provider) => provider.id === editRequest.providerId);
    if (wanted) open(wanted);
    // `open` reads the state of this render alone.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [editRequest, providers]);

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
  // The form of a vendor starts with the facts of the vendor.
  const canEdit = editing !== null && (editing.kind === "ssh" || facts !== undefined);

  return (
    <div className="compute">
      <p className="t-p">
        Each project chooses its own machines in Project settings, in the Execution section.
      </p>
      <p className="t-ui-xs">{NO_LOCAL_ISOLATION}</p>
      {error && (
        <p className="docker-alert" role="alert">
          {error}
        </p>
      )}
      <SettingsCard>
        <SettingsRow
          setting="global/compute:add-machine"
          labelId={labelId}
          wide
          below={
            adding ? (
              <AddMachine
                start={adding}
                onAdded={(provider) => {
                  closeFlow(`${provider.label} is ready.`);
                  reload();
                }}
                onCancel={() => {
                  closeFlow("");
                  // The flow can save a host that it did not finish.
                  reload();
                }}
              />
            ) : (
              said && <p role="status">{said}</p>
            )
          }
        >
          {!adding && (
            <MachineKinds
              labelId={labelId}
              onKind={(kind) => {
                open(null);
                setSaid("");
                setAdding(kind);
              }}
              returnTo={closed}
            />
          )}
        </SettingsRow>
      </SettingsCard>
      {providers === null ? (
        <p className="t-ui-xs">Reading the compute providers…</p>
      ) : (
        <ul className="compute-list">
          {providers.map((provider) =>
            canEdit && editing.id === provider.id ? (
              <li key={provider.id}>
                <ProviderForm
                  provider={editing}
                  facts={facts}
                  busy={saving}
                  error={formError}
                  jumpHosts={providers.filter((one) => one.kind === "ssh")}
                  onSubmit={(input) => void save(input)}
                  onCancel={() => open(null)}
                />
              </li>
            ) : (
              <ProviderRow
                key={provider.id}
                provider={provider}
                onEdit={() => open(provider)}
                onChanged={reload}
                editRef={focusReturn(provider.id)}
              />
            ),
          )}
        </ul>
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
