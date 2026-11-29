/**
 * `GLS-global-settings.md` GLS-FR-LTWF: the confirmation a plugin row's
 * Uninstall asks before it invokes "uninstall plugin".
 *
 * It names the plugin. While the request runs its action is disabled, and so is
 * Escape, so one confirmation sends at most one request.
 */
import { FocusTrapDialog } from "./FocusTrapDialog";

export function UninstallPluginConfirm({
  name,
  busy,
  onCancel,
  onConfirm,
}: {
  name: string;
  /** The request runs. */
  busy: boolean;
  onCancel: () => void;
  onConfirm: () => void;
}) {
  return (
    <div
      className="scrim"
      onClick={(e) => {
        if (e.target === e.currentTarget && !busy) onCancel();
      }}
    >
      <FocusTrapDialog
        className="modal"
        aria-labelledby="uninstall-plugin-title"
        onClose={busy ? null : onCancel}
      >
        <div className="modal__head">
          <div className="modal__title" id="uninstall-plugin-title">
            Uninstall {name}
          </div>
        </div>
        <div className="modal__body">
          <p className="t-p">
            This removes {name} from this machine. You can install it again later.
          </p>
        </div>
        <div className="modal__actions">
          <button className="btn btn--ghost" disabled={busy} onClick={onCancel}>
            Cancel
          </button>
          <button className="btn btn--danger" disabled={busy} onClick={onConfirm}>
            Uninstall
          </button>
        </div>
      </FocusTrapDialog>
    </div>
  );
}
