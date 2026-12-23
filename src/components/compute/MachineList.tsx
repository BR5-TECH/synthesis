/**
 * The VMs the application holds, and the VMs at a vendor with no record
 * (RXU-FR-MACH, RXU-FR-ORPH).
 */
import { useState } from "react";

import { useCountdownClock } from "../../hooks/useCountdownClock";
import type { ComputeMachine, OrphanMachine } from "../../types/compute";
import { formatHourly, formatTimeLeft } from "./computeText";

/** A destroy button that asks once more before it acts. */
function DestroyButton({ name, onDestroy }: { name: string; onDestroy: () => void }) {
  const [armed, setArmed] = useState(false);
  return (
    <button
      type="button"
      className="btn btn--danger btn--sm"
      aria-label={armed ? `Confirm destroy ${name}` : `Destroy ${name}`}
      onBlur={() => setArmed(false)}
      onClick={() => {
        if (armed) onDestroy();
        setArmed(!armed);
      }}
    >
      {armed ? "Confirm destroy" : "Destroy"}
    </button>
  );
}

interface MachineListProps {
  machines: ComputeMachine[];
  orphans: OrphanMachine[];
  onDestroy: (machine: ComputeMachine) => void;
  onDestroyOrphan: (orphan: OrphanMachine) => void;
}

export function MachineList({ machines, orphans, onDestroy, onDestroyOrphan }: MachineListProps) {
  const nowMs = useCountdownClock(machines.map((m) => new Date(m.expiresAtMs).toISOString()));
  return (
    <>
      <h3 className="compute-heading">VMs that the application holds</h3>
      {machines.length === 0 ? (
        <p className="t-ui-xs">No VM is up.</p>
      ) : (
        <ul className="compute-list">
          {machines.map((machine) => (
            <li className="compute-machine" key={machine.id}>
              <span className="compute-machine__what">
                <span className="compute-card__name">{machine.id}</span>
                <span className="t-ui-xs">
                  {[machine.providerLabel, machine.projectName, machine.streamName]
                    .filter(Boolean)
                    .join(" · ")}
                </span>
              </span>
              <span className="compute-machine__cost">
                {formatHourly(machine.hourly, machine.currency)} · ends in{" "}
                {formatTimeLeft(machine.expiresAtMs, nowMs)}
              </span>
              <DestroyButton name={machine.id} onDestroy={() => onDestroy(machine)} />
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
              <li className="compute-machine" key={orphan.vendorId}>
                <span className="compute-machine__what">
                  <span className="compute-card__name">{orphan.name}</span>
                  <span className="t-ui-xs">
                    {[
                      orphan.providerLabel,
                      orphan.address,
                      orphan.createdAt && new Date(orphan.createdAt).toLocaleString(),
                    ]
                      .filter(Boolean)
                      .join(" · ")}
                  </span>
                </span>
                <DestroyButton name={orphan.name} onDestroy={() => onDestroyOrphan(orphan)} />
              </li>
            ))}
          </ul>
        </>
      )}
    </>
  );
}
