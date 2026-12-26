/**
 * A new VM for an environment, with no project yet
 * (`../../../specifications/ui/RNU-remote-environments-ui.md` RNU-FR-QILF).
 */
import { useState, type ReactNode } from "react";

import { chosenOf, NewVm, useNewVm } from "../cloud/NewVm";
import { hourText, vmNameOf } from "../cloud/needModel";
import { AllMatches } from "../cloud/Offers";
import type { ChosenOffer } from "../cloud/useNeed";
import type { VmFailure } from "../cloud/useVmCreation";
import { TextField } from "../compute/formFields";
import type { HostNeed } from "../../types";
import { CopyConsent } from "../move/YourComputers";
import type { CopyChoice } from "./FirstSetup";

interface CreateVmProps {
  copy: CopyChoice;
  failure: VmFailure | null;
  /** What stands above the need. */
  children: ReactNode;
  onCreate: (chosen: ChosenOffer, name: string, need: HostNeed | null) => void;
  onBack: (() => void) | null;
}

export function CreateVm({ copy, failure, children, onCreate, onBack }: CreateVmProps) {
  const vm = useNewVm(null);
  const [name, setName] = useState(() => vmNameOf("synthesis"));
  const [showsAll, setShowsAll] = useState(false);
  const chosen = chosenOf(vm);
  const { need } = vm.need;
  if (showsAll && need)
    return (
      <AllMatches
        state={vm.need}
        need={need}
        onBack={() => setShowsAll(false)}
        onUse={() => setShowsAll(false)}
      />
    );
  return (
    <>
      <div className="modal__body env-dialog__scroll move-body">
        {children}
        {failure && (
          <p className="env-note env-note--error" role="alert">
            {failure.message}
          </p>
        )}
        <NewVm vm={vm} onAll={() => setShowsAll(true)} />
        <TextField label="Name" value={name} onChange={setName} />
        <CopyConsent copy={copy} />
      </div>
      <div className="modal__actions">
        {onBack && (
          <button type="button" className="btn btn--ghost btn--sm" onClick={onBack}>
            Back
          </button>
        )}
        <button
          type="button"
          className="btn btn--primary btn--sm"
          disabled={!chosen || !name.trim()}
          onClick={() => chosen && onCreate(chosen, name.trim(), need)}
        >
          {chosen ? `Create VM, ${hourText(chosen.offer)}` : "Create VM"}
        </button>
      </div>
    </>
  );
}
