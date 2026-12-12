/**
 * CMT-FR-DOWZ: the pages of the discussion chooser. The chooser is never wider
 * than the column: where its tabs do not fit, it shows them in pages, and the
 * page that shows holds the selected discussion.
 *
 * Each page holds as many tabs as fit in the row beside the controls that stay
 * on every page. The width of a tab is the largest width the row measured for
 * it; a tab not measured yet counts as the widest tab measured. A measured
 * width only grows while its element stays in the list, so a page change or a
 * shrunk control never makes the pages go back and forth.
 */
import { useLayoutEffect, useRef, useState, type RefObject } from "react";

/** The width that the pager takes before it was measured once. */
const PAGER_ESTIMATE_PX = 96;

export interface ChooserPages {
  /** The index in the full list of the first tab of the page that shows. */
  start: number;
  /** The index in the full list after the last tab of the page that shows. */
  end: number;
  /** The page that shows, from 0. */
  page: number;
  /** How many pages there are. 1 where every tab fits. */
  pages: number;
  /**
   * The page does not fit even with one tab. The tab and the resolved
   * disclosure then give up width, so the row stays inside the column.
   */
  cramped: boolean;
}

/**
 * CMT-FR-DOWZ: the index of the first tab of each page. Every tab goes on one
 * page where all fit in `room`. Else each page holds as many tabs as fit
 * beside the pager, and at least one.
 */
export function pageStarts(widths: readonly number[], room: number, gap: number, pagerWidth: number): number[] {
  const total = widths.reduce((sum, w) => sum + w, 0) + Math.max(0, widths.length - 1) * gap;
  if (widths.length === 0 || room <= 0 || total <= room) return [0];
  const space = room - pagerWidth - gap;
  const starts = [0];
  let used = 0;
  widths.forEach((width, at) => {
    const next = used === 0 ? width : used + gap + width;
    if (used > 0 && next > space) {
      starts.push(at);
      used = width;
    } else {
      used = next;
    }
  });
  return starts;
}

/** CMT-FR-DOWZ: the page that holds the tab at `index`, or the page kept, inside the pages. */
export function pageOf(starts: readonly number[], index: number, kept: number): number {
  if (index >= 0) {
    let page = 0;
    while (page + 1 < starts.length && starts[page + 1] <= index) page += 1;
    return page;
  }
  return Math.min(Math.max(kept, 0), starts.length - 1);
}

function px(value: string): number {
  const n = Number.parseFloat(value);
  return Number.isFinite(n) ? n : 0;
}

/** The key of a measured element of the row, or null for one the pages ignore. */
function keyOf(el: HTMLElement): string | null {
  if (el.dataset.discussionId) return `tab:${el.dataset.discussionId}`;
  if (el.hasAttribute("data-chooser-pager")) return "pager";
  const fixed = el.getAttribute("data-chooser-fixed");
  return fixed ? `fixed:${fixed}` : null;
}

export function useChooserPages(
  row: RefObject<HTMLElement | null>,
  ids: readonly string[],
  selectedId: string | null,
): ChooserPages {
  const widths = useRef(new Map<string, number>());
  const padding = useRef(0);
  const [room, setRoom] = useState({ inner: 0, gap: 0, version: 0 });
  const [, setResized] = useState(0);

  // The row's size changes with the column's: measure again.
  useLayoutEffect(() => {
    const el = row.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(() => setResized((n) => n + 1));
    observer.observe(el);
    return () => observer.disconnect();
  }, [row]);

  // Each render measures the row and what shows in it.
  useLayoutEffect(() => {
    const el = row.current;
    if (!el) return;
    const style = getComputedStyle(el);
    const gap = px(style.columnGap || style.gap);
    // The cramped row has less padding. The pages count the widest padding
    // that the row had, so that the cramped state does not change the room it
    // is decided on.
    padding.current = Math.max(padding.current, px(style.paddingLeft) + px(style.paddingRight));
    const inner = el.clientWidth - padding.current;
    let grew = false;
    const shown = new Set<string>();
    for (const child of Array.from(el.children) as HTMLElement[]) {
      const key = keyOf(child);
      if (key === null) continue;
      shown.add(key);
      // Fractional widths round up, so a page that fits by the measure fits
      // on the screen too.
      const width = Math.max(child.offsetWidth, Math.ceil(child.getBoundingClientRect().width));
      if (width > (widths.current.get(key) ?? 0)) {
        widths.current.set(key, width);
        grew = true;
      }
    }
    // A tab that left the list and a control that is gone lose their width.
    for (const key of Array.from(widths.current.keys())) {
      const gone = key.startsWith("tab:") ? !ids.includes(key.slice(4)) : key !== "pager" && !shown.has(key);
      if (gone) {
        widths.current.delete(key);
        grew = true;
      }
    }
    if (grew || inner !== room.inner || gap !== room.gap) {
      setRoom({ inner, gap, version: room.version + (grew ? 1 : 0) });
    }
  });

  const known = widths.current;
  const fixedKeys = Array.from(known.keys()).filter((k) => k.startsWith("fixed:"));
  const fixed = fixedKeys.reduce((sum, k) => sum + (known.get(k) ?? 0) + room.gap, 0);
  const widest = Math.max(0, ...ids.map((id) => known.get(`tab:${id}`) ?? 0));
  const tabWidths = widest > 0 ? ids.map((id) => known.get(`tab:${id}`) ?? widest) : [];
  const starts = pageStarts(tabWidths, room.inner - fixed, room.gap, known.get("pager") ?? PAGER_ESTIMATE_PX);
  const kept = useRef(0);
  const selected = selectedId === null ? -1 : ids.indexOf(selectedId);
  const page = pageOf(starts, selected, kept.current);
  kept.current = page;
  const start = starts[page] ?? 0;
  const end = starts[page + 1] ?? ids.length;
  const pager = starts.length > 1 ? (known.get("pager") ?? PAGER_ESTIMATE_PX) + room.gap : 0;
  const onPage = tabWidths.slice(start, end);
  const needed = fixed + pager + onPage.reduce((sum, w) => sum + w, 0) + Math.max(0, onPage.length - 1) * room.gap;
  const cramped = room.inner > 0 && widest > 0 && needed > room.inner;
  return { start, end, page, pages: starts.length, cramped };
}
