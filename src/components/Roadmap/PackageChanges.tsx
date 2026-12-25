/**
 * The change requests of a package (`RMP-roadmap-proposal.md` RMP-FR-KLYF):
 * their names in their order. Each one opens its text in place.
 */
import { DocumentMarkdown } from "../DocumentViewer/DocumentMarkdown";
import type { PackageChange } from "./roadmapModel";

export function PackageChanges({ changes }: { changes: readonly PackageChange[] }) {
  if (changes.length === 0) return null;
  return (
    <section className="rmp-package" aria-label="Change requests of the package">
      <h4 className="rmp-package__title">
        {changes.length} change {changes.length === 1 ? "request" : "requests"}
      </h4>
      <ol className="rmp-package__list">
        {changes.map((change) => (
          <li key={change.key}>
            <details className="rmp-package__change">
              <summary>
                <span className="rmp-package__name">{change.name}</span>
                {change.after && <span className="rmp-package__after">after {change.after}</span>}
              </summary>
              <div className="rmp-package__body">
                {change.body.trim() === "" ? "This change request has no text yet." : <DocumentMarkdown text={change.body} />}
              </div>
            </details>
          </li>
        ))}
      </ol>
    </section>
  );
}
