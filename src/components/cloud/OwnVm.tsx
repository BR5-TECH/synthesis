/**
 * A VM that a dialog made and that is not used yet
 * (`../../../specifications/ui/MPU-move-project-ui.md` MPU-FR-LRGE). It costs, so the
 * author always sees it before the dialog closes.
 */
import { useState } from "react";

import * as api from "../../api";
import { logWarn } from "../../logging";
import { refreshCloudHosts } from "../../state/cloudHosts";
import { computeErrorCode, computeErrorMessage } from "../compute/computeText";

export interface VmThatStays {
  id: string;
  name: string;
  /** Such as `USD 0.48/h`. */
  price: string;
}

/** Delete it now. A refusal gives its sentence. */
export async function deleteOwnVm(vm: VmThatStays): Promise<string | null> {
  try {
    await api.deleteCloudHost(vm.id);
    return null;
  } catch (reason) {
    logWarn(["frontend", "remote"], "a VM was not deleted", { code: computeErrorCode(reason) });
    return computeErrorMessage(reason);
  } finally {
    void refreshCloudHosts();
  }
}

interface OwnVmBoxProps {
  vm: VmThatStays;
  /** Why an earlier delete did not work. */
  error: string;
  onDeleted: () => void;
}

export function OwnVmBox({ vm, error: earlier, onDeleted }: OwnVmBoxProps) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const shown = error || earlier;
  const remove = async () => {
    if (busy) return;
    setBusy(true);
    const refusal = await deleteOwnVm(vm);
    setBusy(false);
    if (refusal === null) onDeleted();
    else setError(refusal);
  };
  return (
    <div className="own-vm">
      <div className="move-chosen">
        <span className="move-chosen__name">{vm.name}</span>
        <span className="move-chosen__note">The VM stays and costs {vm.price}.</span>
        <button
          type="button"
          className="btn btn--danger btn--sm"
          aria-disabled={busy}
          onClick={() => void remove()}
        >
          Delete the VM
        </button>
      </div>
      {shown && (
        <p className="env-note env-note--error" role="alert">
          {shown}
        </p>
      )}
    </div>
  );
}
