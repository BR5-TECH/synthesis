/**
 * DCR-FR-KDBG, DCR-FR-APBE, DCR-FR-JGBZ: the steps of a drawn diagram hunk: their marks, and the way
 * to ask about one of them.
 *
 * The drawing is a widget that ProseMirror builds outside React. So a step says
 * that the author activated it with a DOM event that bubbles, as the height of
 * a diagram does (`DIAGRAM_LAYOUT_EVENT`), and `./StepAsk.tsx` hears it. The
 * figure is one stop of the Tab key: the arrow keys move between its steps, so
 * a large diagram does not stand between the author and the next control.
 */
import { compareSteps, stepsOf, type DiagramStep, type StepMark } from "../../diagram/diagramSteps";
import type { DiagramChange } from "./diagramFence";

/** DCR-FR-APBE: which of the two diagrams of a hunk is drawn. */
export type DiagramSide = "proposed" | "current";

/** The event of a step that the author activated. Its target is the step. */
export const STEP_EVENT = "synthesis-diagram-step";

/** What a figure needs to draw its steps as controls. */
export interface FigureSteps {
  steps: ReadonlyMap<string, DiagramStep>;
  marks: ReadonlyMap<string, StepMark>;
}

const STEP_ATTR = "data-step-id";
const STEPS = `[${STEP_ATTR}]`;

/** The steps of the drawn side of a hunk, or null where its source names none (DCR-FR-ICVH). */
export function figureStepsOf(diagram: DiagramChange, side: DiagramSide): FigureSteps | null {
  const source = side === "current" ? diagram.oldSource : diagram.newSource;
  if (source === null) return null;
  const steps = stepsOf(diagram.kind, source);
  if (steps === null || steps.size === 0) return null;
  return { steps, marks: compareSteps(diagram)?.[side] ?? new Map<string, StepMark>() };
}

/** The attributes of one step, for a node of React and for a node of an SVG alike. */
export function stepAttributes(step: DiagramStep, mark: StepMark | undefined) {
  return {
    [STEP_ATTR]: step.id,
    "data-step-label": step.label,
    ...(mark ? { "data-step-mark": mark } : {}),
    role: "button",
    // DCR-FR-KDBG: the mark is in the name in words, and not in the colour alone.
    "aria-label": mark ? `${step.label}, ${mark} step` : step.label,
    "aria-haspopup": "true",
  } as const;
}

/** The id of the step that a node of a Mermaid drawing shows. */
function mermaidStepId(node: Element): string | null {
  return /(?:^|-)flowchart-(.+)-\d+$/.exec(node.id)?.[1] ?? null;
}

/** DCR-FR-KDBG: make each node of a drawn flowchart a step, with its mark. */
export function markMermaidSteps(svg: Element, { steps, marks }: FigureSteps): void {
  for (const node of svg.querySelectorAll("g.node")) {
    const step = steps.get(mermaidStepId(node) ?? "");
    if (!step) continue;
    const mark = marks.get(step.id);
    for (const [name, value] of Object.entries(stepAttributes(step, mark))) node.setAttribute(name, value);
    if (!mark) continue;
    // A `style` of the source is inline and can be `!important`, so the outline is too.
    const label = node.querySelector(".label");
    for (const shape of node.querySelectorAll<SVGElement>("rect, circle, ellipse, polygon, path")) {
      if (label?.contains(shape) || shape.getAttribute("stroke") === "none") continue;
      shape.style.setProperty("stroke", "var(--step-outline)", "important");
      shape.style.setProperty("stroke-width", "3px", "important");
      // A wide drawing is scaled to the page, and its marks must still show.
      shape.style.setProperty("vector-effect", "non-scaling-stroke");
    }
  }
}

/** The step that `target` is in, or null. */
const stepAt = (target: EventTarget | null): Element | null =>
  target instanceof Element ? target.closest(STEPS) : null;

/** DCR-FR-JGBZ: the pointer and the keys of the steps in `figure`. */
export function wireSteps(figure: HTMLElement): void {
  const all = () => [...figure.querySelectorAll<HTMLElement | SVGElement>(STEPS)];
  /** One step alone takes the Tab key: the one that had the focus last. */
  const rove = (to: Element | undefined) => {
    for (const step of all()) step.setAttribute("tabindex", step === to ? "0" : "-1");
  };
  const activate = (step: Element) => step.dispatchEvent(new CustomEvent(STEP_EVENT, { bubbles: true }));
  figure.addEventListener("click", (event) => {
    const step = stepAt(event.target);
    if (step) activate(step);
  });
  figure.addEventListener("focusin", (event) => {
    const step = stepAt(event.target);
    if (step) rove(step);
  });
  figure.addEventListener("keydown", (event) => {
    const step = stepAt(event.target);
    if (!step) return;
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      activate(step);
      return;
    }
    const steps = all();
    const at = steps.indexOf(step as HTMLElement);
    const next = { ArrowRight: at + 1, ArrowDown: at + 1, ArrowLeft: at - 1, ArrowUp: at - 1, Home: 0, End: steps.length - 1 }[
      event.key
    ];
    if (next === undefined || !steps[next]) return;
    event.preventDefault();
    steps[next].focus();
  });
  rove(all()[0]);
}

/** The step that an event of `STEP_EVENT` names. */
export function stepOfEvent(event: Event): DiagramStep | null {
  const step = stepAt(event.target);
  const id = step?.getAttribute(STEP_ATTR);
  return step && id ? { id, label: step.getAttribute("data-step-label") ?? id } : null;
}
