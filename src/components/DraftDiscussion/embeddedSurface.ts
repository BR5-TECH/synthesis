/**
 * Whether a tab's surface stands inside another surface
 * (`../../../specifications/ui/DSD-dashboard-side.md` DSD-FR-YRMU): the side of
 * the Dashboard shows the content of a Factory tab with no discussion column.
 * The split then counts as hidden, its controls go, and the column opens no
 * discussion. Nothing of the kept state of the tab changes.
 */
import { createContext, useContext } from "react";

const EmbeddedSurfaceContext = createContext(false);

export const EmbeddedSurface = EmbeddedSurfaceContext.Provider;

export const useIsEmbedded = (): boolean => useContext(EmbeddedSurfaceContext);
