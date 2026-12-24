/**
 * The VMs the application holds, and the VMs at a vendor with no record
 * (RXU-FR-MACH, RXU-FR-FDEF, RXU-FR-VYZV, RXU-FR-ORPH).
 */
import { useState } from "react";

import { useCountdownClock } from "../../hooks/useCountdownClock";
import type { ComputeMachine, OrphanMachine } from "../../types/compute";
import {
  costSoFar,
  endFailureText,
  endText,
  formatHourly,
  LOSES,
  machineStateLabel,
} from "./computeText";
import { DestroyMachineButton } from "./DestroyMachineButton";

const joined = (parts: (string | null | false)[]) => parts.filter(Boolean).join(" · ");

/** RXU-FR-FDEF: the last way out for a VM that the application cannot reach. */
function ForgetButton({ name, onForget }: { name: string; onForget: () => Promise<void> }) {
  const [armed, setArmed] = useState(false);
  return (
    <span className="compute-destroy">
      <span className="compute-destroy__loss" role="status">
        {armed ? "The VM can still exist and cost money. Delete it in the console of the vendor." : ""}
      </span>
      <button
        type="button"
        className="btn btn--ghost btn--sm"
        aria-label={armed ? `Confirm removal of the record of ${name}` : `Remove the record of ${name}`}
        onBlur={() => setArmed(false)}
        onClick={(event) => {
          // WebKit does not focus a clicked button.
          event.currentTarget.focus();
          if (armed) void onForget();
          setArmed(!armed);
        }}
      >
        {armed ? "Confirm removal" : "Remove the record"}
      </button>
    </span>
  );
}

interface MachineListProps {
  machines: ComputeMachine[];
  orphans: OrphanMachine[];
  onCheck: () => Promise<void>;
  onDestroy: (machine: ComputeMachine) => Promise<void>;
  onForget: (machine: ComputeMachine) => Promise<void>;
  onDestroyOrphan: (orphan: OrphanMachine) => Promise<void>;
}

export function MachineList({
  machines,
  orphans,
  onCheck,
  onDestroy,
  onForget,
  onDestroyOrphan,
}: MachineListProps) {
  const nowMs = useCountdownClock(machines.map((m) => new Date(m.expiresAtMs).toISOString()));
  const [checking, setChecking] = useState(false);
  const check = async () => {
    if (checking) return;
    setChecking(true);
    try {
      await onCheck();
    } finally {
      setChecking(false);
    }
  };
  return (
    <>
      <div className="compute-heading compute-heading--row">
        <h3 className="compute-heading__text">VMs that the application holds</h3>
        {machines.length > 0 && (
          <button
            type="button"
            className="btn btn--ghost btn--sm"
            // Not `disabled`, so the button keeps the focus during the check.
            aria-disabled={checking}
            onClick={() => void check()}
          >
            {checking ? "Checking…" : "Check now"}
          </button>
        )}
      </div>
      {machines.length === 0 ? (
        <p className="t-ui-xs">No VM is up.</p>
      ) : (
        <ul className="compute-list">
          {machines.map((machine) => (
            <li className="compute-machine" key={machine.id} aria-label={machine.id}>
              <span className="compute-machine__what">
                <span className="compute-card__name">{machine.id}</span>
                <span className="t-ui-xs">
                  {joined([machine.providerLabel, machine.serverType, machine.projectName, machine.streamName])}
                </span>
                <span className="compute-machine__state" data-state={machine.state}>
                  {machineStateLabel(machine.state, machine.billing)}
                  {machine.checkedAtMs !== null &&
                    `, checked at ${new Date(machine.checkedAtMs).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}`}
                </span>
                {machine.endFailure && (
                  <span className="compute-machine__failure" role="alert">
                    {endFailureText(machine.endFailure)}
                  </span>
                )}
              </span>
              <span className="compute-machine__cost">
                <span>
                  {formatHourly(machine.hourly, machine.currency)}, {costSoFar(machine, nowMs)} so far
                </span>
                <span>{endText(machine, nowMs)}</span>
              </span>
              {machine.forgettable && (
                <ForgetButton name={machine.id} onForget={() => onForget(machine)} />
              )}
              <DestroyMachineButton
                name={machine.id}
                loss={LOSES[machine.loses]}
                onDestroy={() => onDestroy(machine)}
              />
            </li>
          ))}
        </ul>
      )}
      {orphans.length > 0 && (
        <>
          <h3 className="compute-heading">VMs with no record</h3>
          <p className="t-ui-xs">
            These VMs carry the label of this application, and it holds no record of them. They
            can still cost money.
          </p>
          <ul className="compute-list">
            {orphans.map((orphan) => (
              <li className="compute-machine" key={orphan.vendorId} aria-label={orphan.name}>
                <span className="compute-machine__what">
                  <span className="compute-card__name">{orphan.name}</span>
                  <span className="t-ui-xs">
                    {joined([
                      orphan.providerLabel,
                      orphan.address,
                      orphan.createdAt && new Date(orphan.createdAt).toLocaleString(),
                    ])}
                  </span>
                  {orphan.owner === "other" && (
                    <span className="compute-machine__state">
                      Another installation of the application made this VM. It can be in use there.
                    </span>
                  )}
                </span>
                <DestroyMachineButton
                  name={orphan.name}
                  loss={
                    orphan.owner === "other"
                      ? "The work of the other installation on this VM is lost."
                      : "All that is on this VM is lost."
                  }
                  onDestroy={() => onDestroyOrphan(orphan)}
                />
              </li>
            ))}
          </ul>
        </>
      )}
    </>
  );
}
