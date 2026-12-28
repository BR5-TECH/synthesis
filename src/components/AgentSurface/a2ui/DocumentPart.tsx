/**
 * The document card of an agent surface (`ASF-agent-surfaces.md` ASF-FR-AQSG,
 * ASF-FR-CXJD, ASF-FR-UDLC, ASF-FR-AZWN): the title of a report, the start of
 * its text, and the way to the document view.
 */
import { useContext, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { createComponentImplementation } from "@a2ui/react";
import { z } from "zod";

import { openSurfaceDocument } from "../../../state/surfaceDocument";
import { CodeFence } from "../../CodeFence";
import { diagramKindOfLanguage } from "../../diagramKind";
import { MessageDiagram, ReopenHostContext } from "../../discussion/MessageDiagram";
import { DocumentCodeContext, DocumentNodes } from "../../DocumentViewer/DocumentMarkdown";
import { Icon } from "../../icons";
import { useSurfaceHost } from "./host";
import { previewOf } from "./preview";

/** ASF-FR-AZWN. */
export const VIEW_DOCUMENT_LABEL = "View document";

/** AUI contract surface: the `Document` extension. */
export const DocumentApi = {
  name: "Document",
  schema: z.object({
    title: z.string(),
    source: z.string(),
    weight: z.number().optional(),
  }),
};

/** ASF-FR-AQSG: a diagram of the preview draws as one of a comment, with no View button. */
function previewFence(text: string, language: string | undefined): ReactNode {
  const kind = diagramKindOfLanguage(language);
  if (kind !== null) return <MessageDiagram kind={kind} source={text} viewable={false} />;
  return <CodeFence text={text} language={language} />;
}

function DocumentCard({
  componentId,
  title,
  source,
}: {
  componentId: string;
  title: string;
  source: string;
}) {
  const { surfaceId } = useSurfaceHost();
  const reopen = useContext(ReopenHostContext);
  const cardRef = useRef<HTMLElement>(null);
  const previewRef = useRef<HTMLDivElement>(null);
  const contentRef = useRef<HTMLDivElement>(null);
  const { nodes, cut } = useMemo(() => previewOf(source, title), [source, title]);
  /** ASF-FR-UDLC: the text is higher than the preview. */
  const [clipped, setClipped] = useState(false);

  // The height of the text changes when a diagram draws and when the column of
  // the conversation gets another width.
  useLayoutEffect(() => {
    const preview = previewRef.current;
    const content = contentRef.current;
    if (!preview || !content) return;
    const measure = () => setClipped(content.scrollHeight > preview.clientHeight + 1);
    measure();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(measure);
    observer.observe(preview);
    observer.observe(content);
    return () => observer.disconnect();
  }, [nodes]);

  const open = () =>
    openSurfaceDocument({ surfaceId, componentId, title, source }, cardRef.current, reopen);
  return (
    <article ref={cardRef} className="surface-document-card" aria-label={title}>
      <header className="surface-document-card__head">
        <Icon.Doc size={14} />
        <span className="surface-document-card__title" title={title}>
          {title}
        </span>
        {/* A locked panel is a disabled `<fieldset>`, which disables each
            `<button>` in it, and ASF-FR-AZWN keeps this control in use there. */}
        <span
          role="button"
          tabIndex={0}
          className="surface-document-card__view"
          aria-label={VIEW_DOCUMENT_LABEL}
          title={VIEW_DOCUMENT_LABEL}
          onClick={open}
          onKeyDown={(event) => {
            if (event.key !== "Enter" && event.key !== " ") return;
            event.preventDefault();
            if (!event.repeat) open();
          }}
        >
          <Icon.Expand size={15} />
        </span>
      </header>
      {/* ASF-FR-UDLC, ASF-FR-AZWN: the preview takes no focus. A click on it opens
          the view, which the button above also does from the keyboard. */}
      <div
        ref={previewRef}
        className="surface-document-card__preview"
        data-faded={cut || clipped ? "true" : undefined}
        data-testid="surface-document-preview"
        onClick={open}
      >
        <div ref={contentRef} className="surface-document-card__text doc doc--ui" inert>
          <DocumentCodeContext.Provider value={previewFence}>
            <DocumentNodes nodes={nodes} />
          </DocumentCodeContext.Provider>
        </div>
      </div>
    </article>
  );
}

export const DocumentPart = createComponentImplementation(DocumentApi, ({ props, context }) => (
  <DocumentCard
    componentId={context.componentModel.id}
    title={typeof props.title === "string" ? props.title : ""}
    source={typeof props.source === "string" ? props.source : ""}
  />
));
