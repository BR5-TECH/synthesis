/** The region of the list of the HLD panel (`HPN-hld-panel.md` HPN-FR-NZZD): a list, or one message in its place. */
import type { ReactNode } from "react";

import { FILTERED_BODY_CLASS, PanelFilteredState } from "../PanelEmptyState";

export function PanelList({ children }: { children: ReactNode }) {
  return <div className="vpanel__body">{children}</div>;
}

export function PanelMessage({ children, action }: { children: string; action?: { label: string; run: () => void } }) {
  return (
    <div className={`${FILTERED_BODY_CLASS} hld-panel__message`}>
      <PanelFilteredState>{children}</PanelFilteredState>
      {action && (
        <button type="button" className="btn btn--sm" onClick={action.run}>
          {action.label}
        </button>
      )}
    </div>
  );
}
