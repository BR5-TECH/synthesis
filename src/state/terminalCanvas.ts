/**
 * TRM-FR-KZPU, TRM-FR-LXHQ: the text of a terminal keeps its size when the
 * display's pixel ratio changes, or when the WebView resets or discards the
 * canvas (`../../specifications/ui/TRM-terminals.md`).
 *
 * ghostty-web 0.4.0 reads `devicePixelRatio` once, when it makes the renderer.
 * It applies its drawing scale with one `ctx.scale()` in `resize()`, and each
 * frame it compares only the canvas width and height and draws only the rows
 * that changed. When the WebView loses the drawing surface and makes it again
 * (for example while the display sleeps), the context goes back to the
 * identity transform but the canvas keeps its size. The library then draws the
 * text at a fraction of its size until the window changes its size.
 *
 * While the window is hidden (another app is full screen, or the window is
 * behind other windows), WebKit can also discard the drawing surface and give
 * the canvas a new one with the identity transform, while `getTransform()`
 * still gives the old scale. No check can see that. So each frame sets the
 * scale again, and when the window shows, takes the focus, or a tab shows,
 * each terminal makes its canvas again and draws all of its rows.
 */
import type { Terminal } from "ghostty-web";
import { logDebug, logInfo, logWarn } from "../logging";

/** The part of the frame buffer that the repair reads. */
interface FrameBuffer {
  getDimensions?: () => { cols: number; rows: number };
}

type Render = (buffer: FrameBuffer, forceAll?: boolean, ...rest: unknown[]) => void;

/** The private parts of the ghostty-web 0.4.0 renderer that the repair uses. */
interface RendererInternals {
  devicePixelRatio?: number;
  metrics?: { width: number; height: number };
  canvas?: { width: number; height: number };
  ctx?: {
    getTransform?: () => { a: number; d: number };
    setTransform?: (a: number, b: number, c: number, d: number, e: number, f: number) => void;
  };
  resize?: (cols: number, rows: number) => void;
  render?: Render;
}

export type CanvasRepairReason = "pixel_ratio" | "state_lost";

/** TRM-FR-LXHQ: why the terminals make their canvas again. */
export type CanvasRedrawReason = "visible" | "focus" | "shown";

/** TRM-FR-LXHQ: the canvas hook of one terminal. */
export interface CanvasKeeper {
  /** The next frame makes the canvas again and draws all of its rows. */
  redraw(reason: CanvasRedrawReason): void;
  /** Stops the window events from reaching this terminal. */
  dispose(): void;
}

/** The transform scale and the pixel ratio are equal to this tolerance. */
const SCALE_TOLERANCE = 1e-3;

function currentRatio(): number {
  const ratio = typeof window === "undefined" ? 1 : window.devicePixelRatio;
  return Number.isFinite(ratio) && ratio > 0 ? ratio : 1;
}

/**
 * TRM-FR-KZPU: why the next frame of `renderer` must repair the canvas, or
 * null when the canvas is correct. A canvas whose size does not agree with the
 * pixel ratio is not a lost state: the library resizes it in the same frame,
 * for example in its own `Terminal.resize()`.
 */
export function canvasRepairNeeded(
  renderer: RendererInternals,
  buffer: FrameBuffer,
  ratio: number,
): CanvasRepairReason | null {
  if (renderer.devicePixelRatio !== ratio) return "pixel_ratio";
  const transform = renderer.ctx?.getTransform?.();
  const size = buffer.getDimensions?.();
  const { metrics, canvas } = renderer;
  if (!transform || !size || !metrics || !canvas) return null;
  if (canvas.width !== size.cols * metrics.width * ratio || canvas.height !== size.rows * metrics.height * ratio)
    return null;
  if (Math.abs(transform.a - ratio) <= SCALE_TOLERANCE && Math.abs(transform.d - ratio) <= SCALE_TOLERANCE) return null;
  return "state_lost";
}

/** TRM-FR-LXHQ: the terminals whose canvas a window event makes again. */
const pending = new Set<{ redraw: boolean }>();
let stopWindowEvents: (() => void) | null = null;

/** TRM-FR-LXHQ, TRM-FR-LNOZ: every terminal makes its canvas again on its next frame; one record. */
function redrawAll(reason: CanvasRedrawReason) {
  for (const state of pending) state.redraw = true;
  logDebug(["frontend"], "terminal canvas redrawn", { reason, terminals: pending.size });
}

/** TRM-FR-LXHQ: the window events that make the canvases again, while a terminal has the hook. */
function followWindow() {
  if (stopWindowEvents || typeof window === "undefined" || typeof document === "undefined") return;
  const onFocus = () => redrawAll("focus");
  const onShow = () => redrawAll("visible");
  const onVisibility = () => {
    if (document.visibilityState === "visible") redrawAll("visible");
  };
  window.addEventListener("focus", onFocus);
  window.addEventListener("pageshow", onShow);
  document.addEventListener("visibilitychange", onVisibility);
  stopWindowEvents = () => {
    window.removeEventListener("focus", onFocus);
    window.removeEventListener("pageshow", onShow);
    document.removeEventListener("visibilitychange", onVisibility);
  };
}

function unfollowWindow() {
  stopWindowEvents?.();
  stopWindowEvents = null;
}

/**
 * TRM-FR-KZPU, TRM-FR-LXHQ: makes the renderer of `term` set its drawing scale
 * before each frame, repair a canvas whose state is wrong, and make its canvas
 * again after a window event or a `redraw()`. Call it after `open()`, which
 * makes the renderer. Where the library has no such renderer, it changes
 * nothing, returns null and, where `warn` is true, logs a `WARN` record
 * (TRM-FR-LNOZ).
 */
export function keepCanvasScale(
  term: Pick<Terminal, "renderer">,
  terminalId: string,
  warn = true,
): CanvasKeeper | null {
  const renderer = term.renderer as unknown as RendererInternals | undefined;
  const original = renderer?.render;
  const resize = renderer?.resize;
  if (!renderer || typeof original !== "function" || typeof resize !== "function") {
    if (warn) logWarn(["frontend"], "terminal canvas scale not kept", { terminalId, reason: "no_renderer_hook" });
    return null;
  }
  const state = { redraw: false };
  // TRM-FR-LNOZ: one record for each repair, not for each frame of a run of them.
  let lastRepair: CanvasRepairReason | null = null;
  renderer.render = function renderAtScale(this: RendererInternals, buffer, forceAll, ...rest) {
    const ratio = currentRatio();
    const reason = canvasRepairNeeded(this, buffer, ratio);
    if (reason && reason !== lastRepair) logInfo(["frontend"], "terminal canvas repaired", { terminalId, reason, ratio });
    lastRepair = reason;
    // The library's own size check sees a new ratio and resizes in this frame.
    if (reason === "pixel_ratio") this.devicePixelRatio = ratio;
    const size = buffer.getDimensions?.();
    // A frame with no size keeps the redraw for the next frame.
    if ((state.redraw || reason === "state_lost") && size) {
      // TRM-FR-LXHQ: a width of 0 first makes sure that the canvas gets a new
      // drawing surface, also where `resize()` writes the same width.
      if (state.redraw && this.canvas) this.canvas.width = 0;
      state.redraw = false;
      resize.call(this, size.cols, size.rows);
      forceAll = true;
    }
    // TRM-FR-KZPU: the scale goes to the drawing surface also where the canvas
    // reports it already, because a new surface can start with no scale.
    const scale = this.devicePixelRatio ?? ratio;
    this.ctx?.setTransform?.(scale, 0, 0, scale, 0, 0);
    return original.call(this, buffer, forceAll, ...rest);
  };
  pending.add(state);
  followWindow();
  return {
    redraw(reason) {
      if (!pending.has(state)) return;
      state.redraw = true;
      logDebug(["frontend"], "terminal canvas redrawn", { reason, terminals: 1 });
    },
    dispose() {
      if (!pending.delete(state)) return;
      if (pending.size === 0) unfollowWindow();
    },
  };
}

/** Resets the terminals and the window events between tests. */
export function resetTerminalCanvasForTest(): void {
  pending.clear();
  unfollowWindow();
}
