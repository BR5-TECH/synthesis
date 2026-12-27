/**
 * A diagram of a conversation: a `mermaid` or `calm` fence of a comment
 * (`CMT-comments.md` CMT-FR-QRFJ, CMT-FR-WFWM, CMT-FR-CSMS) or a `Diagram` of
 * an agent surface (`ASF-agent-surfaces.md` ASF-FR-UZOH, ASF-FR-PDOK).
 *
 * The drawing is the inert one of the Diff viewer. The View control opens the
 * diagram viewer of the Editor on the same source.
 */
import { createContext, useContext, type ReactNode } from "react";

import { CalmStatic } from "../DiffView/CalmStatic";
import { MermaidStatic } from "../DiffView/MermaidStatic";
import { openDiagramSource } from "../DiagramEditor/store";
import type { DiagramKind } from "../diagramKind";
import { Icon } from "../icons";
import { VIEW_DIAGRAM_LABEL } from "../markdownMermaid";

/**
 * GPR-FR-ILUL: how a host that is a floating overlay opens again. The viewer closes it
 * as it opens, because one floating overlay is open at a time (SNV-FR-56).
 */
export const ReopenHostContext = createContext<(() => void) | null>(null);

/**
 * CMT-FR-CSMS: the View control. A locked panel is a disabled `<fieldset>`,
 * which disables each `<button>` in it, and ASF-FR-PDOK keeps this control in
 * use there. So it is not a `<button>`.
 */
function ViewControl({ kind, source }: { kind: DiagramKind; source: string }) {
  const reopen = useContext(ReopenHostContext);
  const open = (control: HTMLElement) =>
    openDiagramSource(kind, source, control.closest("figure"), reopen);
  return (
    <span
      role="button"
      tabIndex={0}
      className="mermaid-view"
      aria-label={VIEW_DIAGRAM_LABEL}
      title={VIEW_DIAGRAM_LABEL}
      onClick={(event) => open(event.currentTarget)}
      onKeyDown={(event) => {
        if (event.key !== "Enter" && event.key !== " ") return;
        event.preventDefault();
        if (!event.repeat) open(event.currentTarget);
      }}
    >
      <Icon.Expand size={15} />
    </span>
  );
}

export function MessageDiagram({
  kind,
  source,
  caption,
  viewable = true,
}: {
  kind: DiagramKind;
  source: string;
  caption?: ReactNode;
  /** ASF-FR-PDOK: false in the dialog of a panel. */
  viewable?: boolean;
}) {
  const Drawing = kind === "calm" ? CalmStatic : MermaidStatic;
  return (
    <figure className="message-diagram">
      <Drawing source={source} controls={viewable && <ViewControl kind={kind} source={source} />}>
        <pre>
          <code>{source}</code>
        </pre>
      </Drawing>
      {caption && <figcaption className="message-diagram__caption">{caption}</figcaption>}
    </figure>
  );
}
