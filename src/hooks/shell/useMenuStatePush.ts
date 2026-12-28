/**
 * SNV-FR-KYRO: push the enabled state of File → Save / Save All and
 * Edit → Find / Find & Replace to the native menu, from the focused project
 * window only.
 *
 * Every project window shares one application menu. A window that pushes while
 * another one has focus greys out Save or Find in the window the user works in,
 * so a window that lost focus pushes nothing, and a window pushes its state
 * again each time it gains focus.
 *
 * Focus is read from the `blur` and `focus` events of the window rather than
 * from `document.hasFocus()` alone: at startup the web view can report no focus
 * before its first focus event, and the first push must not be lost then.
 */
import { useEffect, useRef } from "react";
import * as api from "../../api";
import { logDebug, logWarn } from "../../logging";
import { useSurfaceDocumentViewOpen } from "../../state/surfaceDocument";

export interface MenuState {
  save: boolean;
  saveAll: boolean;
  find: boolean;
  findReplace: boolean;
}

export function useMenuStatePush(tabState: MenuState): void {
  // SDV-FR-CWGF: Find reaches the document view while it is open, also over a
  // tab that has no Find.
  const viewOpen = useSurfaceDocumentViewOpen();
  const state = viewOpen ? { ...tabState, find: true, findReplace: false } : tabState;
  const latest = useRef(state);
  latest.current = state;
  /** True after a `blur` with no `focus` since. */
  const blurred = useRef(false);

  const unfocused = () =>
    blurred.current && !(typeof document !== "undefined" && document.hasFocus());

  const pushSave = () => {
    const { save, saveAll } = latest.current;
    void api.setSaveMenuState(save, saveAll).catch((error: unknown) => {
      logWarn(["frontend"], "save menu state push failed", { error: String(error) });
    });
  };
  const pushFind = () => {
    const { find, findReplace } = latest.current;
    void api.setFindMenuState(find, findReplace).catch((error: unknown) => {
      logWarn(["frontend"], "find menu state push failed", { error: String(error) });
    });
  };
  const pushRef = useRef({ pushSave, pushFind, unfocused });
  pushRef.current = { pushSave, pushFind, unfocused };

  useEffect(() => {
    const onBlur = () => {
      blurred.current = true;
    };
    const onFocus = () => {
      blurred.current = false;
      logDebug(["frontend"], "menu state pushed for the window that gained focus", {
        ...latest.current,
      });
      pushRef.current.pushSave();
      pushRef.current.pushFind();
    };
    window.addEventListener("blur", onBlur);
    window.addEventListener("focus", onFocus);
    return () => {
      window.removeEventListener("blur", onBlur);
      window.removeEventListener("focus", onFocus);
    };
  }, []);

  // SNV-FR-28 / SNV-FR-30: greying the item is what disables its accelerator
  // too, so this is also what makes ⌘S a no-op on a Dashboard tab.
  useEffect(() => {
    if (pushRef.current.unfocused()) return;
    pushRef.current.pushSave();
  }, [state.save, state.saveAll]);

  // SNV-FR-43 / SNV-FR-LMSB / SNV-FR-DXPS.
  useEffect(() => {
    if (pushRef.current.unfocused()) return;
    pushRef.current.pushFind();
  }, [state.find, state.findReplace]);
}
