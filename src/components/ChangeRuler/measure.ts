/**
 * The geometry of the change ruler
 * (`../../../specifications/ui/CRL-change-ruler.md`).
 *
 * Pure functions: they read the rendered content of a scroller and turn it
 * into marks in the ruler's own pixels. The component and the hook hold no
 * arithmetic of their own, so the placement is tested here without a layout.
 */

/** The kind of a run: added, removed, or both on one row (CRL-FR-CIIN). */
export type ChangeKind = "add" | "del" | "mod";

/** The attribute a surface puts on each element that is a change. */
export const CHANGE_ATTR = "data-change";

/** One changed element, as a surface reports it. */
export interface ChangeElement {
  element: Element;
  kind: ChangeKind;
  /** Elements with the same id are one run, whatever lies between them. */
  id?: string;
}

/** A run of changed content, in the scroller's content pixels. */
export interface ChangeRun {
  top: number;
  height: number;
  kind: ChangeKind;
  id?: string;
}

/** A run placed on the ruler, in the ruler track's pixels. */
export interface RulerMark {
  top: number;
  height: number;
  kind: ChangeKind;
  id?: string;
  /** The top of the run in the content, for the scroll a click makes. */
  contentTop: number;
}

/** CRL-FR-VKKC: the smallest mark that a reader can still see. */
export const MIN_MARK_PX = 3;
/** CRL-FR-FKPQ: what a click on a mark keeps above the start of its run. */
export const MARK_HEADROOM_PX = 96;

/** The props that mark an element as a change of a kind, or none. */
export function changeProps(kind: ChangeKind | null | undefined): { "data-change"?: ChangeKind } {
  return kind ? { [CHANGE_ATTR]: kind } : {};
}

function isChangeKind(value: string | null): value is ChangeKind {
  return value === "add" || value === "del" || value === "mod";
}

/**
 * Every element under `root` that carries `data-change`, outermost only. A
 * side-by-side row and the cells inside it are one change, not three.
 */
export function collectMarkedElements(root: Element): ChangeElement[] {
  const out: ChangeElement[] = [];
  for (const element of root.querySelectorAll(`[${CHANGE_ATTR}]`)) {
    const outer = element.parentElement?.closest(`[${CHANGE_ATTR}]`);
    if (outer && root.contains(outer)) continue;
    const kind = element.getAttribute(CHANGE_ATTR);
    if (isChangeKind(kind)) out.push({ element, kind });
  }
  return out;
}

/** The attribute a hunk part carries where its classes do not say its kind. */
export const HUNK_KIND_ATTR = "data-hunk-kind";

/** The kind of a hunk from what its parts carry. */
function hunkKindFromClasses(parts: Element[]): ChangeKind {
  for (const part of parts) {
    const named = part.getAttribute(HUNK_KIND_ATTR);
    if (named === "replace") return "mod";
    if (isChangeKind(named)) return named;
  }
  let add = false;
  let del = false;
  for (const part of parts) {
    if (part.classList.contains("hunk--add")) add = true;
    if (part.classList.contains("hunk--del") || part.classList.contains("hunk--del-foot")) {
      del = true;
    }
  }
  if (add && del) return "mod";
  if (add) return "add";
  if (del) return "del";
  return "mod";
}

/**
 * The parts of every hunk a review draws under `root`, each with the hunk's
 * id. Where `kinds` names a hunk's kind it wins over what its classes say.
 */
export function collectHunkElements(
  root: Element,
  attr: string,
  kinds?: ReadonlyMap<string, ChangeKind>,
): ChangeElement[] {
  const byId = new Map<string, Element[]>();
  for (const element of root.querySelectorAll(`[${attr}]`)) {
    const id = element.getAttribute(attr);
    if (!id) continue;
    const parts = byId.get(id);
    if (parts) parts.push(element);
    else byId.set(id, [element]);
  }
  const out: ChangeElement[] = [];
  for (const [id, parts] of byId) {
    const kind = kinds?.get(id) ?? hunkKindFromClasses(parts);
    for (const element of parts) out.push({ element, kind, id });
  }
  return out;
}

/**
 * CRL-FR-DCWR: the runs of changed content, in content pixels. Adjacent
 * elements of one kind merge into one run, and the parts of one id merge
 * whatever lies between them.
 */
export function collectRuns(scroller: Element, elements: ChangeElement[]): ChangeRun[] {
  const origin = scroller.getBoundingClientRect().top - scroller.scrollTop;
  // A change under a hidden or closed part has no box, and would read as a
  // change at the very top. Where the engine cannot say, it counts as shown.
  const shown = elements.filter(
    ({ element }) =>
      typeof element.checkVisibility !== "function" || element.checkVisibility(),
  );
  const boxes = shown.map(({ element, kind, id }) => {
    const rect = element.getBoundingClientRect();
    const top = rect.top - origin;
    return { top, bottom: top + rect.height, kind, id };
  });

  const byId = new Map<string, (typeof boxes)[number]>();
  const loose: typeof boxes = [];
  for (const box of boxes) {
    if (box.id === undefined) {
      loose.push(box);
      continue;
    }
    const seen = byId.get(box.id);
    if (seen) {
      seen.top = Math.min(seen.top, box.top);
      seen.bottom = Math.max(seen.bottom, box.bottom);
    } else {
      byId.set(box.id, { ...box });
    }
  }

  loose.sort((a, b) => a.top - b.top);
  const merged: typeof boxes = [];
  for (const box of loose) {
    const last = merged[merged.length - 1];
    // One pixel of slack: rows that touch can round to a gap between them.
    if (last && last.kind === box.kind && box.top <= last.bottom + 1) {
      last.bottom = Math.max(last.bottom, box.bottom);
    } else {
      merged.push({ ...box });
    }
  }

  return [...merged, ...byId.values()]
    .sort((a, b) => a.top - b.top)
    .map(({ top, bottom, kind, id }) => ({
      top,
      height: Math.max(0, bottom - top),
      kind,
      ...(id === undefined ? {} : { id }),
    }));
}

/**
 * CRL-FR-DCWR / CRL-FR-VKKC: the runs on a track `trackHeight` pixels high,
 * as a fraction of the full scroll height. A mark never leaves the track.
 */
export function toRulerMarks(
  runs: ChangeRun[],
  scrollHeight: number,
  trackHeight: number,
  minPx = MIN_MARK_PX,
): RulerMark[] {
  const scale = scrollHeight > 0 && trackHeight > 0 ? trackHeight / scrollHeight : 0;
  const marks = runs.map((run): RulerMark => {
    const height = Math.max(minPx, run.height * scale);
    const top = Math.max(0, Math.min(run.top * scale, trackHeight - height));
    return {
      top,
      height,
      kind: run.kind,
      contentTop: run.top,
      ...(run.id === undefined ? {} : { id: run.id }),
    };
  });
  // Runs that a margin keeps apart in the content, such as two paragraphs,
  // touch on the track: there they are one run. A mark with an id stays its own.
  const merged: RulerMark[] = [];
  for (const mark of marks) {
    const last = merged[merged.length - 1];
    if (
      last &&
      last.id === undefined &&
      mark.id === undefined &&
      last.kind === mark.kind &&
      mark.top <= last.top + last.height + 1
    ) {
      last.height = Math.max(last.height, mark.top + mark.height - last.top);
    } else {
      merged.push({ ...mark });
    }
  }
  return merged;
}

/** CRL-FR-FBFM: the band of the visible part, in track pixels. */
export function bandFor(
  scrollTop: number,
  clientHeight: number,
  scrollHeight: number,
  trackHeight: number,
): { top: number; height: number } {
  if (scrollHeight <= 0 || trackHeight <= 0) return { top: 0, height: 0 };
  const scale = trackHeight / scrollHeight;
  const height = Math.min(trackHeight, clientHeight * scale);
  const top = Math.max(0, Math.min(scrollTop * scale, trackHeight - height));
  return { top, height };
}

function clampScroll(top: number, scrollHeight: number, clientHeight: number): number {
  return Math.max(0, Math.min(top, Math.max(0, scrollHeight - clientHeight)));
}

/**
 * CRL-FR-BISG: the scroll offset that puts the place the click is at in the
 * middle of the visible part.
 */
export function scrollTargetFor(
  y: number,
  trackHeight: number,
  scrollHeight: number,
  clientHeight: number,
): number {
  if (trackHeight <= 0) return 0;
  const place = (y / trackHeight) * scrollHeight;
  return clampScroll(place - clientHeight / 2, scrollHeight, clientHeight);
}

/** CRL-FR-FKPQ: the scroll offset that shows a run with headroom above it. */
export function markScrollTarget(
  contentTop: number,
  scrollHeight: number,
  clientHeight: number,
): number {
  return clampScroll(contentTop - MARK_HEADROOM_PX, scrollHeight, clientHeight);
}

/**
 * The kind of an aligned pair of a side-by-side view: a side alone is added
 * or removed, and a changed pair with both sides is changed.
 */
export function pairChange(pair: {
  changed: boolean;
  old: unknown;
  new: unknown;
}): ChangeKind | null {
  if (!pair.changed) return null;
  if (pair.old != null && pair.new != null) return "mod";
  if (pair.new != null) return "add";
  if (pair.old != null) return "del";
  return null;
}
