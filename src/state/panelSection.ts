/**
 * The saved section of a bottom-panel surface: the Git panel section
 * (`GIT-git.md` GIT-FR-SLKV) and the Runs panel section (`RUN-runs.md`
 * RUN-FR-10). Each is one field of the per-project layout record
 * (`SNV-shell-navigation.md` SNV-FR-RKWD), read and merged only through
 * `layoutPreferences.ts`.
 *
 * The rules are the same for both surfaces:
 *
 * - The panel shows the saved section when it first renders, or the default
 *   where none is saved or the saved value is not a section of this build.
 * - A section the author chooses, or a route from another surface selects, is
 *   saved.
 * - A choice or a route made before the read lands wins over the read.
 */
import { useEffect, useMemo, useRef, useState } from "react";

import { logWarn } from "../logging";
import type { LayoutPreferences } from "../types";
import { loadLayoutPreferences, patchLayoutPreferences } from "./layoutPreferences";

/** The layout record fields that hold a panel section. */
export type SectionField = "gitSection" | "runsSection";

export interface SavedSection<T extends string> {
  section: T;
  /** Show `next` and save it. */
  choose: (next: T) => void;
  /**
   * The read of the saved section has landed, or a choice made it
   * unnecessary. Until then the panel shows the default and loads nothing for
   * it, so it does not load a section it is about to leave.
   */
  ready: boolean;
}

/**
 * The route nonce each surface took last. A surface that unmounts and mounts
 * again gets the same route as a prop again, and a route it already took must
 * not move the section off the one the author chose since.
 */
const takenRoutes = new Map<SectionField, number>();

/** True once for each new route nonce of `field`. */
export function takeSectionRoute(field: SectionField, nonce: number | undefined): boolean {
  if (nonce === undefined || takenRoutes.get(field) === nonce) return false;
  takenRoutes.set(field, nonce);
  return true;
}

/** Tests: forget every route taken. */
export function resetSectionRoutesForTest(): void {
  takenRoutes.clear();
}

/**
 * The section of one surface, restored from and saved to the layout record of
 * `projectKey`. With no project key nothing is read or saved, and the default
 * shows.
 */
export function useSavedSection<T extends string>(
  projectKey: string | undefined,
  field: SectionField,
  sections: readonly T[],
  fallback: T,
): SavedSection<T> {
  const [section, setSection] = useState<T>(fallback);
  /** The project whose section is known: the read landed, or a choice was made. */
  const [readyFor, setReadyFor] = useState<string | null>(null);
  /**
   * The section the record holds, as far as this panel knows, so a choice of
   * that section writes nothing. `null` where it is not known: nothing read
   * yet, or the last write failed.
   */
  const recorded = useRef<T | null>(null);
  /** The project in which the author or a route chose a section, so the read keeps it. */
  const chosenIn = useRef<string | null>(null);
  // Read through a ref, so `choose` keeps one identity for the life of the panel.
  const keyRef = useRef(projectKey);
  keyRef.current = projectKey;
  const sectionsRef = useRef(sections);
  sectionsRef.current = sections;

  useEffect(() => {
    // What this panel knows of the record belongs to one project.
    recorded.current = null;
    if (!projectKey) return;
    let cancelled = false;
    void loadLayoutPreferences(projectKey)
      .then((prefs: LayoutPreferences) => {
        if (cancelled) return;
        setReadyFor(projectKey);
        if (chosenIn.current === projectKey) return;
        const saved = prefs[field];
        const known = sectionsRef.current.find((s) => s === saved);
        if (saved != null && known === undefined) {
          // A value of a newer build, or a hand edit. The value is not logged.
          logWarn(["frontend"], "a saved panel section is not known", { field });
        }
        recorded.current = known ?? null;
        setSection(known ?? fallback);
      })
      .catch((error: unknown) => {
        // `loadLayoutPreferences` answers `{}` for a failed read; this is a
        // last guard. The default section stays.
        if (cancelled) return;
        setReadyFor(projectKey);
        logWarn(["frontend"], "the saved panel section could not be read", {
          field,
          error: String(error),
        });
      });
    return () => {
      cancelled = true;
    };
    // The section list and the default are constants of the caller.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [projectKey, field]);

  const choose = useMemo(
    () => (next: T) => {
      const key = keyRef.current;
      chosenIn.current = key ?? "";
      setReadyFor(key ?? "");
      setSection(next);
      if (!key || recorded.current === next) return;
      recorded.current = next;
      void patchLayoutPreferences(key, { [field]: next }).catch((error: unknown) => {
        // The panel keeps the section on screen, and the next choice writes
        // again.
        if (recorded.current === next) recorded.current = null;
        logWarn(["frontend"], "the panel section could not be saved", {
          field,
          error: String(error),
        });
      });
    },
    [field],
  );

  return { section, choose, ready: !projectKey || readyFor === projectKey };
}
