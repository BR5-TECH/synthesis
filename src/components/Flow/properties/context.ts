/**
 * What the property rows and the status control of a card read and ask for in
 * a GitHub plan (`MIV-map-issue-view.md` MIV-FR-KKWN .. MIV-FR-ODWE,
 * `DBR-delivery-board.md` DBR-FR-EGPC). The host of the plan gives it. In a
 * file plan there is none, so no property of a tracker can change.
 */
import { createContext, useContext } from "react";

import type { PropertyField, PropertyState } from "../../../state/delivery/propertyEdits";
import type { ReadyEffect } from "../../../types/factory";
import type { PlanCatalog } from "../../../types/mapPlan";

export interface PlanProperties {
  /** The name of the tracker, as every text names it. */
  tracker: string;
  stateOf: (itemId: string, field: PropertyField) => PropertyState | undefined;
  /** MIV-FR-VRXV: the lists of the pickers, or null before the read. */
  catalog: PlanCatalog | null;
  catalogFailed: boolean;
  /** Read the lists, where they are not here. `again` reads them also where they are. */
  readCatalog: (again?: boolean) => void;
  /** MIV-FR-ZFFS: what the Ready status does for an item, or undefined before the read. */
  readyEffect: (itemId: string) => ReadyEffect | undefined;
  /** MIV-FR-ZFFS: read it again, as the status picker opens. */
  readReadyEffect: (itemId: string) => void;
  /** MIV-FR-QJDF: the token cannot write. */
  forbidden: boolean;
  onChangeToken?: () => void;
  setStatus: (itemId: string, status: string) => void;
  setAssignees: (itemId: string, add: string[], remove: string[]) => void;
  setLabels: (itemId: string, add: string[], remove: string[]) => void;
  createLabel: (itemId: string, name: string) => void;
  /** The item id of a milestone, or null for none. */
  setMilestone: (itemId: string, milestoneId: string | null) => void;
  /** MIV-FR-DGAJ: save a description. `base` is the text that the author started from. */
  describe: (itemId: string, text: string, base: string) => void;
  /** MIV-FR-YFKK: Retry. MIV-FR-EVBM: set the value of the author after all. */
  sendAgain: (itemId: string, field: PropertyField) => void;
  /** MIV-FR-EVBM: keep the value of the tracker. */
  keepTracker: (itemId: string, field: PropertyField) => void;
}

export const PlanPropertiesContext = createContext<PlanProperties | null>(null);

export const usePlanProperties = (): PlanProperties | null => useContext(PlanPropertiesContext);
