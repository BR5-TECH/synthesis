/**
 * DCR-FR-JGBZ: what a step of a drawn diagram offers when the author activates
 * it: **Ask** with the name of the agent.
 *
 * It stands in the scroller of the document, over the step, so it moves with
 * the text. The step is a node of a ProseMirror widget, so it is heard by its
 * event (`./diagramStepMarks.ts`). Escape and a press elsewhere close it, and a
 * drawing that is made again takes it away.
 */
import { useEffect, useRef, useState } from "react";

import type { DiagramStep } from "../../diagram/diagramSteps";
import { DIAGRAM_LAYOUT_EVENT } from "../markdownMermaid";
import { STEP_EVENT, stepOfEvent } from "./diagramStepMarks";
import { HUNK_ATTR } from "./hunkConstants";

interface OpenStep {
  hunkId: string;
  step: DiagramStep;
  element: Element;
  top: number;
  left: number;
}

export function StepAsk({
  hostRef,
  agentOf,
  onOpen,
  onAsk,
}: {
  /** The scroller of the document. */
  hostRef: React.RefObject<HTMLElement | null>;
  /** The name of the agent of a hunk, or null where the hunk takes no question now. */
  agentOf: (hunkId: string) => string | null;
  /** The author activated a step of this hunk, so the review goes to the hunk. */
  onOpen: (hunkId: string) => void;
  onAsk: (hunkId: string, step: DiagramStep) => void;
}) {
  const [open, setOpen] = useState<OpenStep | null>(null);
  const button = useRef<HTMLButtonElement>(null);
  const latest = useRef({ agentOf, onOpen });
  latest.current = { agentOf, onOpen };

  useEffect(() => {
    const host = hostRef.current;
    if (!host) return;
    const onStep = (event: Event) => {
      const step = stepOfEvent(event);
      const element = event.target as Element;
      const hunkId = element.closest(`[${HUNK_ATTR}]`)?.getAttribute(HUNK_ATTR);
      if (!step || !hunkId || latest.current.agentOf(hunkId) === null) return;
      latest.current.onOpen(hunkId);
      const box = element.getBoundingClientRect();
      const frame = host.getBoundingClientRect();
      setOpen({
        hunkId,
        step,
        element,
        top: box.bottom - frame.top + host.scrollTop,
        left: box.left - frame.left + host.scrollLeft,
      });
    };
    const onLayout = () => setOpen((held) => (held && !held.element.isConnected ? null : held));
    host.addEventListener(STEP_EVENT, onStep);
    host.addEventListener(DIAGRAM_LAYOUT_EVENT, onLayout);
    return () => {
      host.removeEventListener(STEP_EVENT, onStep);
      host.removeEventListener(DIAGRAM_LAYOUT_EVENT, onLayout);
    };
  }, [hostRef]);

  const element = open?.element ?? null;
  useEffect(() => {
    if (element === null) return;
    button.current?.focus({ preventScroll: true });
    // A step at the foot of the view has its question below the edge.
    button.current?.parentElement?.scrollIntoView?.({ block: "nearest" });
    const onPress = (event: PointerEvent) => {
      const target = event.target as Node;
      if (!button.current?.parentElement?.contains(target)) setOpen(null);
    };
    document.addEventListener("pointerdown", onPress, true);
    return () => document.removeEventListener("pointerdown", onPress, true);
  }, [element]);

  const agent = open && agentOf(open.hunkId);
  if (!open || agent === null) return null;
  return (
    <div
      className="dds-step"
      role="group"
      aria-label={`Step ${open.step.label}`}
      data-testid="diagram-step-ask"
      style={{ top: open.top, left: open.left }}
      onKeyDown={(event) => {
        if (event.key !== "Escape") return;
        // The key belongs to this control, and not to the side or the tab around it.
        event.preventDefault();
        event.stopPropagation();
        setOpen(null);
        if (open.element instanceof HTMLElement || open.element instanceof SVGElement) open.element.focus();
      }}
    >
      <button
        ref={button}
        type="button"
        className="btn btn--primary btn--sm"
        onClick={() => {
          setOpen(null);
          onAsk(open.hunkId, open.step);
        }}
      >
        Ask {agent}
      </button>
      <span className="dds-step__label t-ui-xs" title={open.step.label}>
        {open.step.label}
      </span>
    </div>
  );
}
