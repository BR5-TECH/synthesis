/** WQU-FR-UOQY: the release of a hold, from the chip and from its menu. */
import { useLayoutEffect, useRef, useState } from "react";

import * as api from "../../api";
import { logInfo, logWarn } from "../../logging";
import { factoryErrorCode } from "../../state/factoryErrors";
import { showFactoryDone, showFactoryRefusal } from "../../state/factoryToasts";
import type { FactoryState } from "../../types";

export async function releaseHold(itemId: string, onState: (state: FactoryState) => void): Promise<void> {
  try {
    const next = await api.releaseFactoryHold(itemId);
    logInfo(["frontend"], "factory hold released", { itemId });
    showFactoryDone("Hold released");
    onState(next);
  } catch (e) {
    logWarn(["frontend"], "factory hold not released", { itemId, code: factoryErrorCode(e) });
    showFactoryRefusal("Hold not released", e);
  }
}

export function ReleaseHold({ itemId, name, onState }: { itemId: string; name: string; onState: (state: FactoryState) => void }) {
  const [busy, setBusy] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  // The button goes with the hold. Where it has the focus, the chip takes it.
  useLayoutEffect(() => {
    const own = button.current;
    const chip = own?.parentElement?.querySelector<HTMLElement>(`[data-testid="queue-chip-${itemId}"]`);
    return () => {
      if (!chip || document.activeElement !== own) return;
      if (chip.tabIndex < 0) chip.tabIndex = -1;
      chip.focus();
    };
  }, [itemId]);
  return (
    <button
      ref={button}
      type="button"
      className="btn btn--ghost btn--sm"
      data-testid={`queue-release-${itemId}`}
      aria-label={`Release ${name}`}
      // A disabled button loses the focus before the release answers.
      aria-disabled={busy}
      onClick={() => {
        if (busy) return;
        setBusy(true);
        void releaseHold(itemId, onState).finally(() => setBusy(false));
      }}
    >
      Release
    </button>
  );
}
