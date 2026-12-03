/**
 * TRM-FR-CSFB, TRM-FR-AGHY: the line under the Terminals panel header while
 * macOS keeps Synthesis from running in the background, so a persistent
 * terminal does not survive a quit. It is part of the panel, not a toast.
 */
import * as api from "../../api";
import { logDebug, logWarn } from "../../logging";
import { errorCode } from "../../state/terminals";
import { showToast } from "../../state/toasts";
import type { PersistenceStatus } from "../../types";

/** TRM-FR-CSFB: the exact text of the line. */
export const PERSISTENCE_NOTICE =
  "Terminals end when Synthesis quits. Allow Synthesis in the background to keep them.";

export function TerminalPersistenceNotice({ status }: { status: PersistenceStatus }) {
  if (status !== "needs_approval") return null;
  const open = () => {
    logDebug(["frontend"], "terminal login items open requested");
    api.openLoginItems().catch((err: unknown) => {
      logWarn(["frontend"], "terminal login items could not be opened", { code: errorCode(err) });
      showToast({
        key: "terminal-login-items",
        level: "Error",
        title: "Login Items could not be opened.",
        body: "",
        address: null,
      });
    });
  };
  return (
    <div className="terminals-panel__notice" role="note">
      <span className="terminals-panel__notice-text">{PERSISTENCE_NOTICE}</span>
      <button type="button" className="btn btn--default btn--sm" onClick={open}>
        Open Login Items
      </button>
    </div>
  );
}
