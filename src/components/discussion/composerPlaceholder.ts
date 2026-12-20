/**
 * FFL-FR-AUNT: the placeholder that a host of the discussion column gives each
 * composer of the column, such as `Ask about this merge`. Absent, a composer
 * keeps its own placeholder.
 */
import { createContext } from "react";

export const ComposerPlaceholderContext = createContext<string | null>(null);
