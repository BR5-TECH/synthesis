/** Draws the choice of `state/hostPicker` over a window. */
import { useRef, useState } from "react";

import { useModalFocus } from "../../hooks/useModalFocus";
import { useHostPick, type HostPick } from "../../state/hostPicker";
import type { HostFolder } from "../../types";
import { HostFolderBrowser } from "./HostFolderBrowser";

export function HostPickerHost() {
  const pick = useHostPick();
  return pick ? <HostPickerDialog key={pick.id} pick={pick} /> : null;
}

function HostPickerDialog({ pick }: { pick: HostPick }) {
  const [folder, setFolder] = useState<HostFolder | null>(null);
  const ref = useRef<HTMLDivElement>(null);
  const cancel = () => pick.answer(null);
  useModalFocus(ref, cancel, { capture: true });
  return (
    <div className="scrim env-dialog__scrim">
      <div
        ref={ref}
        className="modal env-dialog"
        role="dialog"
        aria-modal="true"
        aria-label={pick.title}
        tabIndex={-1}
      >
        <div className="modal__head">
          <div className="modal__title">{pick.title}</div>
        </div>
        <div className="modal__body env-dialog__scroll">
          <HostFolderBrowser
            environment={pick.environment}
            start={pick.start}
            files={!pick.directory}
            onChange={setFolder}
            onFile={pick.answer}
          />
        </div>
        <div className="modal__actions">
          <button type="button" className="btn btn--ghost btn--sm" onClick={cancel}>
            Cancel
          </button>
          {pick.directory && (
            <button
              type="button"
              className="btn btn--primary btn--sm"
              disabled={!folder}
              onClick={() => folder && pick.answer(folder.path)}
            >
              Choose this folder
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
