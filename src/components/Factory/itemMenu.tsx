/**
 * The menu of one item of the work queue (`WQU-work-queue.md` WQU-FR-SHRU,
 * WQU-FR-NRBJ, WQU-FR-MMNV, WQU-FR-LVUN, WQU-FR-WWIC): its autonomy level, its
 * merge rule, its hold, the shelf, and its waits for other projects. A lane, a
 * chip, and a row of **Who has it** offer the same entries.
 */
import { useState, type ReactNode } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";

import * as api from "../../api";
import { logInfo, logWarn } from "../../logging";
import { factoryErrorCode } from "../../state/factoryErrors";
import { showFactoryRefusal } from "../../state/factoryToasts";
import type { FactoryLevel, FactoryState, MergeRule } from "../../types";
import type { OverflowMenuEntry } from "../OverflowMenu";
import { LEVELS } from "./factoryModel";
import { ExternalBlockerDialog, removeExternalBlocker, ShelfDialog } from "./ItemDialogs";
import { releaseHold } from "./ReleaseHold";

const FLOW_REASON = "The plan must be a GitHub Project";

/** WQU-FR-SHRU: set the own level of an item. Null takes the level above it. */
export async function setItemLevel(
  itemId: string,
  level: FactoryLevel | null,
  scope: "milestone" | "item",
  onState: (state: FactoryState) => void,
): Promise<void> {
  try {
    const next = await api.setFactoryAutonomy({ kind: "item", itemId }, level);
    logInfo(["frontend"], "factory autonomy set", { scope, level: level ?? "inherited" });
    onState(next);
  } catch (e) {
    logWarn(["frontend"], "factory autonomy refused", { scope, code: factoryErrorCode(e) });
    showFactoryRefusal("Autonomy not changed", e);
  }
}

async function setMergeRule(itemId: string, rule: MergeRule | null, onState: (state: FactoryState) => void): Promise<void> {
  try {
    const next = await api.setFactoryMergeRule({ kind: "item", itemId }, rule);
    logInfo(["frontend"], "own merge rule changed", { rule: rule ?? "project" });
    onState(next);
  } catch (e) {
    logWarn(["frontend"], "own merge rule refused", { code: factoryErrorCode(e) });
    showFactoryRefusal("Merge rule not changed", e);
  }
}

export interface ItemMenu {
  /** WQU-FR-SHRU: the own level of an item, else the one above it. */
  levels: (itemId: string, above: string) => OverflowMenuEntry[];
  /** FMR-FR-FJRP: the own merge rule of a feature, else the one of the project. */
  mergeRules: (itemId: string) => OverflowMenuEntry[];
  /** WQU-FR-MMNV, WQU-FR-LVUN: the entries of each item. */
  shared: (itemId: string, name: string) => OverflowMenuEntry[];
  /** The dialog that an entry opened, or null. */
  dialog: ReactNode;
}

export function useItemMenu({
  state,
  isGithub,
  onState,
  returnFocus,
  onDialogClosed,
}: {
  state: FactoryState | null;
  isGithub: boolean;
  onState: (state: FactoryState) => void;
  /** The element that takes the focus back from a dialog. */
  returnFocus: () => HTMLElement | null;
  onDialogClosed?: () => void;
}): ItemMenu {
  const [dialog, setDialog] = useState<{ kind: "shelf" | "blocker"; itemId: string; name: string } | null>(null);

  const levels: ItemMenu["levels"] = (itemId, above) => {
    const own = state?.autonomy.items.find((m) => m.itemId === itemId)?.level ?? null;
    const set = (level: FactoryLevel | null) => () => void setItemLevel(itemId, level, "item", onState);
    return [
      { label: above, checked: own === null, onSelect: set(null) },
      ...LEVELS.map((l) => ({ label: l.label, checked: own === l.level, onSelect: set(l.level) })),
    ];
  };
  const mergeRules: ItemMenu["mergeRules"] = (itemId) => {
    const own = state?.mergeRule.features.find((f) => f.itemId === itemId)?.rule ?? null;
    const set = (rule: MergeRule | null) => () => void setMergeRule(itemId, rule, onState);
    return [
      { label: "Merge: project rule", checked: own === null, onSelect: set(null) },
      { label: "Merge: ask me", checked: own === "ask", onSelect: set("ask") },
      { label: "Merge: when green", checked: own === "when_green", onSelect: set("when_green") },
    ];
  };
  const shared: ItemMenu["shared"] = (itemId, name) => {
    const item = state?.items.find((i) => i.itemId === itemId);
    return [
      ...(item?.status === "held" ? [{ label: "Release", onSelect: () => void releaseHold(itemId, onState) }] : []),
      { label: "Put on the shelf…", onSelect: () => setDialog({ kind: "shelf", itemId, name }) },
      {
        label: "Waits for another project…",
        onSelect: () => setDialog({ kind: "blocker", itemId, name }),
        ...(isGithub ? {} : { disabled: FLOW_REASON }),
      },
      ...(item?.externalWaits ?? []).flatMap((wait) => [
        {
          label: `Open issue: ${wait.title}`,
          onSelect: () => void openUrl(wait.url).catch(() => logWarn(["frontend"], "external blocker not opened", {})),
        },
        { label: `Remove: ${wait.title}`, onSelect: () => void removeExternalBlocker(itemId, wait.url, onState) },
      ]),
    ];
  };

  const close = () => {
    setDialog(null);
    onDialogClosed?.();
  };
  return {
    levels,
    mergeRules,
    shared,
    dialog:
      dialog?.kind === "shelf" ? (
        <ShelfDialog
          target={{ kind: "item", itemId: dialog.itemId }}
          name={dialog.name}
          onClose={close}
          returnFocus={returnFocus()}
          onState={onState}
        />
      ) : dialog?.kind === "blocker" ? (
        <ExternalBlockerDialog
          itemId={dialog.itemId}
          name={dialog.name}
          onClose={close}
          returnFocus={returnFocus()}
          onState={onState}
        />
      ) : null,
  };
}
