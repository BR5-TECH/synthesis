/**
 * HVW-FR-05, HVW-FR-LBQI, HVW-FR-ZKTM: the plan of a past version on the canvas
 * of `FLO-flow.md`, read-only.
 */
import { useMemo, useState } from "react";

import { parseFlowDocument, type StoredLayout } from "../../state/flowDocument";
import { EMPTY_LAYOUT, FlowLayoutStore } from "../../state/flowLayouts";
import { flowLayoutScope, type OpenableArtifact, type VersionReference } from "../../types";
import { FlowCanvas } from "../Flow";
import type { FlowPlanBinding } from "../Flow/binding";

/**
 * HVW-FR-05: a layout of this view alone. The stored layout places the items of
 * the present plan, so each item of a version takes its automatic place.
 */
class UnsavedLayouts extends FlowLayoutStore {
  ensure(scope: string): void {
    if (this.get(scope) === null) this.keep(scope, EMPTY_LAYOUT);
  }

  save(scope: string, layout: StoredLayout): Promise<void> {
    this.keep(scope, layout);
    return Promise.resolve();
  }
}

const REFUSED = { ok: false, error: "A past version is read-only." } as const;

export function FlowAtVersion({
  flowId,
  body,
  references,
  onOpenArtifact,
  onOpenDraftById,
}: {
  flowId: string;
  body: string;
  references: readonly VersionReference[];
  onOpenArtifact?: (item: OpenableArtifact) => void;
  onOpenDraftById?: (draftId: string) => void;
}) {
  const parsed = useMemo(() => parseFlowDocument(body), [body]);
  const [layouts] = useState(() => new UnsavedLayouts());
  const binding = useMemo<FlowPlanBinding | null>(
    () =>
      parsed.ok
        ? {
            kind: "plan",
            scope: flowLayoutScope(flowId),
            document: parsed.doc,
            states: null,
            overlaps: null,
            tracker: [],
            repository: "",
            layouts,
            heldReferences: new Set(references.filter((r) => r.present).map((r) => r.id)),
            onEdit: () => Promise.resolve(REFUSED),
            onRemoveRequest: () => {},
          }
        : null,
    [flowId, parsed, references, layouts],
  );
  if (!parsed.ok)
    return (
      <div className="changes-state" data-state="error" role="alert">
        This version is not a Flow that can be shown. {parsed.error}
      </div>
    );
  return (
    binding && (
      <FlowCanvas
        binding={binding}
        inert
        onOpenArtifact={onOpenArtifact}
        onOpenDraftById={onOpenDraftById}
      />
    )
  );
}
