/** The add flow over the start dialog (GSD-FR-EXFL, RXU-FR-ACQN). */
import { useRef } from "react";

import { useModalFocus } from "../../hooks/useModalFocus";
import type { ComputeProvider } from "../../types/compute";
import { AddMachine } from "./AddMachine";

interface AddMachineModalProps {
  onAdded: (provider: ComputeProvider) => void;
  onClose: () => void;
}

export function AddMachineModal({ onAdded, onClose }: AddMachineModalProps) {
  const ref = useRef<HTMLDivElement>(null);
  useModalFocus(ref, onClose, { capture: true });
  return (
    <div className="scrim env-dialog__scrim">
      <div
        ref={ref}
        className="modal env-dialog"
        role="dialog"
        aria-modal="true"
        aria-label="Add a machine"
        tabIndex={-1}
      >
        <div className="modal__head">
          <div className="modal__title">Add a machine</div>
        </div>
        <div className="modal__body env-dialog__scroll">
          <AddMachine project onAdded={onAdded} onCancel={onClose} />
        </div>
      </div>
    </div>
  );
}
