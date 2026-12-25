/**
 * The view of the Factory region that is restored per project: the selected
 * milestone of the Delivery widget (`DSH-dashboard.md` DSH-FR-DFDW), the
 * component filter (`FRG-factory-region.md` FRG-FR-YHJH), and the filter of the
 * work queue for features delivered outside the Factory (`WQU-work-queue.md`
 * WQU-FR-ZVNH).
 *
 * The values live in the per-project layout record (`factoryView`). The
 * selection writes nothing to the plan or to the Factory state.
 */
import { useCallback, useEffect, useRef, useState } from "react";

import { logWarn } from "../logging";
import type { FactoryViewPreferences } from "../types";
import { loadLayoutPreferences, patchLayoutPreferences } from "./layoutPreferences";

export interface FactoryView {
  /** DSH-FR-DFDW: the selected milestone, or null where none is selected. */
  milestone: string | null;
  /** FRG-FR-YHJH: the selected component, or null for Program. */
  component: string | null;
  /** WQU-FR-ZVNH: the work queue shows the features delivered outside the Factory. */
  showDelivered: boolean;
  /** FFL-FR-VFDN: the brief shows its headline alone. */
  briefFolded: boolean;
  /** FFL-FR-AGJN: the author dismissed the line of the unset role slots. */
  briefSetupDismissed: boolean;
}

const EMPTY: FactoryView = {
  milestone: null,
  component: null,
  showDelivered: false,
  briefFolded: false,
  briefSetupDismissed: false,
};
/** The fields that the author chose before the stored view was read. */
const NOT_CHOSEN = { milestone: false, component: false, showDelivered: false, briefFolded: false, briefSetupDismissed: false };

/** The view of `prefs`, with a value that is not a string read as unset. */
export function readFactoryView(prefs: { factoryView?: FactoryViewPreferences | null }): FactoryView {
  const saved = prefs.factoryView ?? {};
  return {
    milestone: typeof saved.selectedMilestone === "string" ? saved.selectedMilestone : null,
    component: typeof saved.component === "string" ? saved.component : null,
    showDelivered: saved.showDeliveredOutside === true,
    briefFolded: saved.briefFolded === true,
    briefSetupDismissed: saved.briefSetupDismissed === true,
  };
}

/**
 * The restored view of the project `projectKey`, and its two setters. With no
 * project key the view is kept for the life of the surface alone.
 */
export function useFactoryView(projectKey: string | undefined): FactoryView & {
  selectMilestone: (itemId: string | null) => void;
  selectComponent: (name: string | null) => void;
  setShowDelivered: (on: boolean) => void;
  setBriefFolded: (folded: boolean) => void;
  dismissBriefSetup: () => void;
} {
  const [view, setView] = useState<FactoryView>(EMPTY);
  // A choice made before the read lands wins over the read, for its own
  // field alone: the other field still takes the stored value.
  const chosen = useRef(NOT_CHOSEN);

  useEffect(() => {
    chosen.current = NOT_CHOSEN;
    setView(EMPTY);
    if (!projectKey) return;
    let cancelled = false;
    void loadLayoutPreferences(projectKey).then((prefs) => {
      if (cancelled) return;
      const stored = readFactoryView(prefs);
      setView((v) => ({
        milestone: chosen.current.milestone ? v.milestone : stored.milestone,
        component: chosen.current.component ? v.component : stored.component,
        showDelivered: chosen.current.showDelivered ? v.showDelivered : stored.showDelivered,
        briefFolded: chosen.current.briefFolded ? v.briefFolded : stored.briefFolded,
        briefSetupDismissed: chosen.current.briefSetupDismissed ? v.briefSetupDismissed : stored.briefSetupDismissed,
      }));
    });
    return () => {
      cancelled = true;
    };
  }, [projectKey]);

  const save = useCallback(
    (patch: Partial<FactoryViewPreferences>) => {
      if (!projectKey) return;
      void patchLayoutPreferences(projectKey, (base) => ({
        factoryView: { ...(base.factoryView ?? {}), ...patch },
      })).catch((error: unknown) => {
        logWarn(["frontend"], "the factory view could not be saved", { error: String(error) });
      });
    },
    [projectKey],
  );

  const selectMilestone = useCallback(
    (itemId: string | null) => {
      chosen.current = { ...chosen.current, milestone: true };
      setView((v) => ({ ...v, milestone: itemId }));
      save({ selectedMilestone: itemId });
    },
    [save],
  );

  const selectComponent = useCallback(
    (name: string | null) => {
      chosen.current = { ...chosen.current, component: true };
      setView((v) => ({ ...v, component: name }));
      save({ component: name });
    },
    [save],
  );

  const setShowDelivered = useCallback(
    (on: boolean) => {
      chosen.current = { ...chosen.current, showDelivered: true };
      setView((v) => ({ ...v, showDelivered: on }));
      save({ showDeliveredOutside: on });
    },
    [save],
  );

  const setBriefFolded = useCallback(
    (folded: boolean) => {
      chosen.current = { ...chosen.current, briefFolded: true };
      setView((v) => ({ ...v, briefFolded: folded }));
      save({ briefFolded: folded });
    },
    [save],
  );

  const dismissBriefSetup = useCallback(() => {
    chosen.current = { ...chosen.current, briefSetupDismissed: true };
    setView((v) => ({ ...v, briefSetupDismissed: true }));
    save({ briefSetupDismissed: true });
  }, [save]);

  return { ...view, selectMilestone, selectComponent, setShowDelivered, setBriefFolded, dismissBriefSetup };
}
