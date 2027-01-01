import { useEffect, useState } from "react";

import { DEFAULT_MARGINS } from "../components/pageView/geometry";
import { onAppPreferencesChanged } from "../events";
import { logDebug, logWarn } from "../logging";
import { loadAppPreferences, refreshAppPreferences } from "../state/appPreferences";
import type { AppPreferences, DocxMarginsMm } from "../types";

const same = (a: DocxMarginsMm, b: DocxMarginsMm) =>
  a.top === b.top && a.bottom === b.bottom && a.left === b.left && a.right === b.right;

/**
 * PGV-FR-KXSD: the margins of a DOCX page. They follow a change that the
 * Settings window saves, with no reload. Reads nothing while `wanted` is false.
 */
export function useDocxMargins(wanted: boolean): DocxMarginsMm {
  const [margins, setMargins] = useState(DEFAULT_MARGINS);
  useEffect(() => {
    if (!wanted) return;
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    const adopt = (prefs: AppPreferences) => {
      if (cancelled) return;
      const next = { ...DEFAULT_MARGINS, ...prefs.docxMarginsMm };
      setMargins((held) => (same(held, next) ? held : next));
    };
    const readFailed = (error: unknown) =>
      logWarn(["frontend"], "the margins of a page were not read", { error: String(error) });
    void loadAppPreferences().then(adopt).catch(readFailed);
    void onAppPreferencesChanged(() => {
      void refreshAppPreferences().then(adopt).catch(readFailed);
    })
      .then((stop) => {
        if (cancelled) stop();
        else unlisten = stop;
      })
      .catch((error: unknown) => {
        // Outside the Tauri runtime there is no event bus.
        logDebug(["frontend"], "the margins of a page do not follow Settings", {
          error: String(error),
        });
      });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [wanted]);
  return margins;
}
