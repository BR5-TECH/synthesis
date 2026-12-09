/**
 * SMP-FR-JVCU: the saved Map view of a project. The active lens, the
 * **dependencies**, **gaps only**, and **unplanned** toggles, whether the
 * docked inspector is open, and whether the Discussion column is hidden are
 * kept per project in the layout record (`SNV-shell-navigation.md`
 * SNV-FR-RKWD). The selections, the views, and the focused subtree are not.
 *
 * The map session (`session.ts`) applies the saved values when a new session
 * starts, and writes each change through `persistMapView`.
 */
import { logDebug, logWarn } from "../../logging";
import type { MapViewPreferences } from "../../types";
import { patchLayoutPreferences } from "../layoutPreferences";

/** The saved fields that the author can change in the session. */
export type MapViewField = keyof MapViewPreferences;

/**
 * Write the changed fields of the Map view into the record. The fields merge
 * into the stored `mapView` inside the serialised patch, so a write of one
 * field never drops the fields that an earlier write stored.
 */
export function persistMapView(projectKey: string, fields: MapViewPreferences): void {
  void patchLayoutPreferences(projectKey, (base) => ({
    mapView: { ...(base.mapView ?? {}), ...fields },
  })).then(
    () => {
      logDebug(["frontend"], "the map view was stored", { fields: Object.keys(fields).join(",") });
    },
    (error: unknown) => {
      // What the author chose stays on screen. Only the next session misses it.
      logWarn(["frontend"], "the map view was not stored", {
        fields: Object.keys(fields).join(","),
        error: error instanceof Error ? error.name : typeof error,
      });
    },
  );
}

/** A saved boolean, or undefined for a value that is absent or not a boolean. */
export function savedFlag(value: unknown): boolean | undefined {
  return typeof value === "boolean" ? value : undefined;
}

/** A saved lens this build knows, or undefined. */
export function savedLens(value: unknown): "delivery" | "specifications" | undefined {
  return value === "delivery" || value === "specifications" ? value : undefined;
}
