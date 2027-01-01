import { Icon } from "../icons";
import type { PageViewControls } from "./usePageView";

/** PGV-FR-JYLC, PGV-FR-DNAV, PGV-FR-FWLQ: shows the rich text as pages. */
export function PageViewToggle({ controls }: { controls: PageViewControls }) {
  const { on, locked, onToggle } = controls;
  const label = on ? "Hide pages" : "Show pages";
  return (
    <button
      type="button"
      className="btn btn--ghost btn--icon"
      aria-label={label}
      aria-pressed={on}
      title={locked ?? label}
      aria-description={locked}
      disabled={locked !== undefined}
      data-active={on}
      data-testid="editor-page-view-toggle"
      onClick={onToggle}
    >
      <Icon.Pages size={15} />
    </button>
  );
}
