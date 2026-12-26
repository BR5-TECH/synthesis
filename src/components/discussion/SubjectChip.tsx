/**
 * The subject of the next message (`DSH-dashboard.md` DSH-FR-ODRO,
 * `FFL-factory-floor.md` FFL-FR-FKUE, `HLE-hld-editor.md` HLE-FR-BABV): one chip
 * above the field, with the name of what the author selected.
 */
import { Icon } from "../icons";

export function SubjectChip({ label, onRemove }: { label: string; onRemove?: () => void }) {
  return (
    <span className="dash-subject" data-testid="composer-subject">
      <span className="dash-subject__name" title={label}>
        {label}
      </span>
      {onRemove && (
        <button type="button" aria-label={`Do not send ${label}`} onClick={onRemove}>
          <Icon.X size={10} />
        </button>
      )}
    </span>
  );
}
