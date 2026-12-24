import { afterEach, beforeEach, vi } from "vitest";

import "@testing-library/jest-dom/vitest";

// TRM-FR-XBVB: the terminal library loads WebAssembly, which jsdom does not
// run, so every test sees a recording fake.
vi.mock("ghostty-web", () => import("./ghosttyMock"));

import { resetSharedReadsForTest } from "../state/sharedRead";
import { cancelAllScheduledWrites } from "../state/writeSchedule";

/**
 * jsdom implements `Element.getClientRects` and **not** `Range.getClientRects`,
 * which is a gap rather than a difference of opinion: the CSSOM view spec
 * defines both, and code that measures a text selection reaches for the Range
 * one.
 *
 * ProseMirror does exactly that. Its `DOMObserver` listens for `selectionchange`
 * on the document, and a flush that decides the selection moved calls
 * `scrollToSelection` → `coordsAtPos` → `singleRect(range)` → `getClientRects()`
 * — which throws `TypeError: target.getClientRects is not a function`. The throw
 * happens inside a DOM event listener rather than inside a test's own call
 * stack, so Vitest cannot attribute it to a test: it surfaces as an **unhandled
 * error**, which fails the run with every assertion passing. That is the worst
 * shape a failure can take, and it is why this is polyfilled rather than
 * suppressed.
 *
 * Zero rects are the honest answer here. jsdom performs no layout at all, so its
 * `Element.getBoundingClientRect` already returns zeros; a Range reporting the
 * same is consistent with the rest of the environment rather than a fiction
 * invented for this one call. ProseMirror reads the zeros, computes a scroll
 * offset of zero, and scrolls nothing — which is the correct outcome in a
 * document that has no viewport.
 *
 * Layout-dependent behaviour is therefore still not testable under jsdom, and
 * this does not pretend otherwise: it is what the browser verification pass
 * exists for. What this buys is that a test which merely *moves a caret* no
 * longer takes the whole suite down.
 */
function installRangeRectPolyfill(): void {
  if (typeof Range === "undefined") return;
  const proto = Range.prototype as Range & {
    getClientRects?: () => DOMRectList;
    getBoundingClientRect?: () => DOMRect;
  };
  const zeroRect = (): DOMRect =>
    typeof DOMRect === "function"
      ? new DOMRect(0, 0, 0, 0)
      : ({
          x: 0,
          y: 0,
          top: 0,
          left: 0,
          right: 0,
          bottom: 0,
          width: 0,
          height: 0,
          toJSON: () => ({}),
        } as DOMRect);

  if (typeof proto.getClientRects !== "function") {
    // Array-like and empty: `singleRect` reads `.length`, indexes it, and calls
    // `Array.prototype.find` on it, all of which an empty array satisfies — and
    // an empty list is what a Range in an unlaid-out document genuinely has.
    proto.getClientRects = () =>
      Object.assign([], { item: () => null }) as unknown as DOMRectList;
  }
  if (typeof proto.getBoundingClientRect !== "function") {
    proto.getBoundingClientRect = zeroRect;
  }
}

installRangeRectPolyfill();

/**
 * The short timers a finished test left armed, so the one kind that fires
 * **after** its environment is gone can be let run while it is still there.
 *
 * `@tiptap/react` does not destroy an editor when the component unmounts: it
 * schedules the destruction on a 1 ms timer and destroys only if the component
 * has not remounted by then (`EditorInstanceManager.scheduleDestroy`), which is
 * how it survives React's double-invoked effects. Unmounting one Editor arms two
 * such timers. Nothing in a test advances real time after Testing Library's
 * cleanup, so when a file's last test unmounts an editor those timers are still
 * pending when Vitest tears the jsdom environment down for that file — and the
 * callback then reaches `EditorView.destroy`, which touches `window`, and throws
 * `ReferenceError: window is not defined`.
 *
 * That throw happens inside a timer callback rather than inside any test's own
 * call stack, so Vitest cannot attribute it to a test: it surfaces as an
 * **unhandled error**, which fails the run with every assertion passing — the
 * same worst shape the Range polyfill above exists to prevent, and the reason
 * this is fixed here rather than suppressed. It is also a race: whether the
 * timer beats the teardown depends on machine load, so the same working copy
 * passes one run and fails the next.
 *
 * Only timers of a few milliseconds are tracked, which is the shape of a
 * deferred teardown; a long poll a test left armed is not one of these and is
 * left alone. A test running under fake timers schedules through the fake
 * `setTimeout` rather than this wrapper, so nothing real is pending for it and
 * nothing here has anything to do.
 */
const SHORT_TIMER_MS = 5;
const pendingShortTimers = new Set<unknown>();

function trackShortTimers(): void {
  const realSetTimeout = globalThis.setTimeout;
  const realClearTimeout = globalThis.clearTimeout;
  type SetTimeout = typeof globalThis.setTimeout;

  const tracked = ((handler: TimerHandler, timeout?: number, ...args: unknown[]) => {
    if ((timeout ?? 0) > SHORT_TIMER_MS || typeof handler !== "function") {
      return (realSetTimeout as SetTimeout)(
        handler as TimerHandler,
        timeout,
        ...(args as []),
      );
    }
    // The handle is captured by the wrapper the timer runs, so a timer that
    // fires normally takes itself out of the set and the set holds only what is
    // genuinely still armed.
    let handle: unknown;
    handle = (realSetTimeout as SetTimeout)(
      ((...fired: unknown[]) => {
        pendingShortTimers.delete(handle);
        (handler as (...a: unknown[]) => void)(...fired);
      }) as TimerHandler,
      timeout,
      ...(args as []),
    );
    pendingShortTimers.add(handle);
    return handle as ReturnType<SetTimeout>;
  }) as SetTimeout;

  globalThis.setTimeout = tracked;
  globalThis.clearTimeout = ((handle?: unknown) => {
    pendingShortTimers.delete(handle);
    return (realClearTimeout as (h?: unknown) => void)(handle);
  }) as typeof globalThis.clearTimeout;
}

trackShortTimers();

/**
 * The tests that prove "nothing is written to web storage" need the jsdom
 * `localStorage` and `sessionStorage`. On Node 25 and later, Node puts its own
 * stores on the global, and Vitest does not replace them: `localStorage` is
 * then `undefined` and `sessionStorage` is a Node store that jsdom does not
 * know. A test that skips a missing store then passes and proves nothing.
 * `test.execArgv` in `vitest.config.ts` removes the Node stores. This check
 * stops the run if that flag stops having its effect.
 */
function requireJsdomStorage(): void {
  for (const name of ["localStorage", "sessionStorage"] as const) {
    if (!(globalThis[name] instanceof Storage)) {
      throw new Error(
        `${name} is not the jsdom Storage; check test.execArgv in vitest.config.ts`,
      );
    }
  }
}

// The tests of the `logic` area run without a DOM (CIP-FR-RDCY).
if (typeof window !== "undefined") requireJsdomStorage();

/**
 * VOM-FR-NCHC, CTA-FR-SZOC, VOM-FR-KEMU: the live bubble, the speech post, and
 * the app preferences cache are module stores. Each test starts with them
 * empty, so a value of one test does not show in the next test.
 *
 * Imported here and not at the top, for the reason the block below gives.
 */
beforeEach(async () => {
  const [{ resetLiveBubbleForTest }, { resetSpeechPostsForTest }, { resetAppPreferencesCache }] =
    await Promise.all([
      import("../state/liveBubble"),
      import("../state/speechPosts"),
      import("../state/appPreferences"),
    ]);
  resetLiveBubbleForTest();
  resetSpeechPostsForTest();
  resetAppPreferencesCache();
  // MBW-main-branch-write.md: every guard read answers a branch that is not a
  // main branch, so a test that is not about the confirmation never sees one.
  // A test of the confirmation installs reads of its own.
  const { resetMainBranchWriteForTest } = await import("../state/mainBranchWrite");
  resetMainBranchWriteForTest();
  // CPR-FR-RWOE: the open pull requests are one store for every opener, so a
  // read that runs or answers late in one test must not reach the next one.
  const { resetOpenPullRequestsForTest } = await import("../state/openPullRequests");
  resetOpenPullRequestsForTest();
  // EZM-FR-SOZM: the editor zoom level is one store for the window, so a level,
  // a pinch, or a settle timer from one test must not reach the next one.
  const { resetEditorZoomForTest } = await import("../state/editorZoom");
  resetEditorZoomForTest();
  // TAB-FR-WQPN / GIT-FR-SLKV / RUN-FR-10: the save of the tab strip holds a
  // bound source and a timer, and the Git and Runs routes remember the route
  // they took. None of it may reach the next test.
  const [{ resetWorkspaceSaveForTest }, { resetSectionRoutesForTest }] = await Promise.all([
    import("../state/workspaceSave"),
    import("../state/panelSection"),
  ]);
  resetWorkspaceSaveForTest();
  resetSectionRoutesForTest();
  // EDT-FR-MSCV: the legend state of the diagram overlays is one store for the
  // window, so a legend hidden in one test must not stay hidden in the next.
  const { resetDiagramLegendForTest } = await import("../state/diagramLegend");
  resetDiagramLegendForTest();
  // CTA-FR-ESAQ: the terminal records of agent turns are module state, so a
  // turn that ended in one test does not read as ended in the next one.
  const { resetTerminalTurnsForTest } = await import("../state/discussionSession");
  resetTerminalTurnsForTest();
  // PWN-FR-WRAP: the window project id is module state. Each test starts with no
  // project in its window, and with the payload field off, so a test of one
  // feature compares the arguments of that feature alone. The tests of the
  // wrapper switch the field on.
  // TRM-FR-LAZH / TRM-FR-ITAK: the terminal list and the terminal of each tab
  // are module stores of the window, so nothing of one test reaches the next.
  const [{ resetTerminalsForTest }, { resetTerminalViewsForTest }, { resetTerminalThemePreferenceForTest }, ghostty] =
    await Promise.all([
      import("../state/terminals"),
      import("../state/terminalViews"),
      import("../state/terminalThemes"),
      import("./ghosttyMock"),
    ]);
  resetTerminalsForTest();
  resetTerminalViewsForTest();
  // TRM-FR-IUMC: the Terminal theme of Settings is a module store of the window too.
  // It lives in web storage, which the tests without a DOM do not have.
  if (typeof localStorage !== "undefined") resetTerminalThemePreferenceForTest();
  ghostty.fakeTerminals.length = 0;
  ghostty.fakeWriteFailure.error = null;
  ghostty.fakeInstances.length = 0;
  ghostty.fakeLoadFailure.error = null;
  ghostty.fakeLoadGate.promise = null;
  ghostty.fakeLoadGate.waiting = 0;
  ghostty.fakeNoRenderer.on = false;
  ghostty.fakeNoLinkHook.on = false;
  ghostty.fakeNoLinkProvider.on = false;
  if (typeof document !== "undefined") {
    for (const tip of document.querySelectorAll(".terminal-link-tooltip")) tip.remove();
  }
  ghostty.fakeNoRenderHook.on = false;
  ghostty.fakeInitCalls.count = 0;
  const { resetInvokeOrderForTest, setPayloadProjectIdEnabled, setWindowProjectId } =
    await import("../api/invoke");
  resetInvokeOrderForTest();
  setWindowProjectId(null);
  setPayloadProjectIdEnabled(false);
});

/**
 * EDT-FR-70 / FLO-FR-27: put down whatever the finished test left scheduled.
 *
 * A document's rest is a real timer held by its session store, and a test that
 * abandons a store rather than clearing it leaves that timer armed. It would
 * then fire in the middle of some later test — writing through whichever backend
 * mock is installed by then, against an id the two tests happen to share — which
 * reads as a mystery save appearing from nowhere. The application never needs
 * this: it clears its stores when the project closes.
 *
 * And then let the short timers of the block above **run**, inside the
 * environment that is still standing. Running them is what the library intends
 * — the editor is disposed rather than abandoned — and it is what keeps the
 * callback out of a torn-down jsdom. Anything still armed after that turn could
 * only fire later than the environment lives, so it is cleared.
 */
afterEach(async () => {
  cancelAllScheduledWrites();
  resetSharedReadsForTest();
  // The jsdom stores live for one test file. Clear them, so that a write in one
  // test does not show in the next test.
  if (typeof window !== "undefined") {
    localStorage.clear();
    sessionStorage.clear();
  }
  // CVP-FR-47: the discussion session store and the focus registry live outside
  // any component, so a test that leaves text, turns, or a surface in them would
  // show it to the next test.
  // Imported here and not at the top, because a static import would load the
  // module graph before a test file's `vi.mock` calls take effect.
  const [
    { clearAllDiscussionSessions },
    { resetDiscussionFocus },
    { resetImplementedAgenticVendorsForTest },
    { resetDiscussionColumns },
  ] = await Promise.all([
    import("../state/discussionSession"),
    import("../state/discussionFocus"),
    import("../components/agenticImplemented"),
    import("../state/discussionColumn"),
  ]);
  clearAllDiscussionSessions();
  resetDiscussionFocus();
  // DDS-FR-PNXR / CMT-FR-30: a column a test hid or split stays so in the store,
  // and would open hidden or split in the next test.
  resetDiscussionColumns();
  // AII-FR-OTQY: a test that opens the vendor gate must not leave it open.
  resetImplementedAgenticVendorsForTest();
  if (pendingShortTimers.size === 0 || vi.isFakeTimers()) {
    pendingShortTimers.clear();
    return;
  }
  // One real turn of the timer phase, which is past the deadline of every timer
  // this set can hold. Taken only when something is armed, so a suite of tests
  // that mount nothing pays nothing for it.
  await new Promise<void>((resolve) =>
    setTimeout(resolve, SHORT_TIMER_MS + 1),
  );
  for (const handle of pendingShortTimers) {
    clearTimeout(handle as ReturnType<typeof setTimeout>);
  }
  pendingShortTimers.clear();
});
