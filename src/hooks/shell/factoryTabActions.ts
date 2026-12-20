/**
 * The Factory tabs (`TAB-tabs.md` TAB-FR-02, TAB-FR-RHHY, TAB-FR-LQME).
 *
 * Viewer-only tabs, each identified by its subject: the roadmap proposal, a
 * feature, a change request, a run, a merge, and Reconcile. A Factory tab
 * carries no `artifactId` and no `draftId`, so it holds no editing session and
 * File → Save stays unavailable while it is active (SNV-FR-28).
 */
import type { Dispatch, MutableRefObject, SetStateAction } from "react";

import { logDebug } from "../../logging";
import { factoryTabId } from "../../state/factoryTabs";
import type { FactoryTabTarget, Tab } from "../../types";
import { neverEmpty } from "./tabRecords";

export interface FactoryTabDeps {
  tabsRef: MutableRefObject<Tab[]>;
  setTabs: Dispatch<SetStateAction<Tab[]>>;
  setActiveTab: Dispatch<SetStateAction<string>>;
  activateTab: (id: string) => void;
}

export interface FactoryTabActions {
  openTab: (target: FactoryTabTarget, label: string) => void;
  relabel: (target: FactoryTabTarget, label: string) => void;
  close: (target: FactoryTabTarget) => void;
}

/** TAB-FR-RHHY: the record of a Factory tab. */
export function factoryTabRecord(target: FactoryTabTarget, label: string): Tab {
  const record: Tab = { id: factoryTabId(target), label, kind: "factory", factory: target };
  // CRA-FR-QZWS: the change request tab carries the header chip `CR`.
  if (target.kind === "change_request") return { ...record, chip: "CR", type: "spec" };
  return record;
}

export function createFactoryTabActions(deps: FactoryTabDeps): FactoryTabActions {
  const { tabsRef, setTabs, setActiveTab, activateTab } = deps;

  /** TAB-FR-RHHY: a request for a tab that shows already focuses that tab. */
  const openTab = (target: FactoryTabTarget, label: string) => {
    const id = factoryTabId(target);
    setTabs((ts) => (ts.some((t) => t.id === id) ? ts : [...ts, factoryTabRecord(target, label)]));
    activateTab(id);
  };

  const relabel = (target: FactoryTabTarget, label: string) => {
    const id = factoryTabId(target);
    setTabs((ts) =>
      ts.some((t) => t.id === id && t.label !== label)
        ? ts.map((t) => (t.id === id ? { ...t, label } : t))
        : ts,
    );
  };

  const close = (target: FactoryTabTarget) => {
    const id = factoryTabId(target);
    if (!tabsRef.current.some((t) => t.id === id)) return;
    // Computed before either setter, so the focus move never reads an empty list.
    const remaining = neverEmpty(tabsRef.current.filter((t) => t.id !== id));
    tabsRef.current = remaining;
    setTabs((ts) => neverEmpty(ts.filter((t) => t.id !== id)));
    setActiveTab((current) =>
      remaining.some((t) => t.id === current) ? current : (remaining[remaining.length - 1]?.id ?? current),
    );
    logDebug(["frontend"], "factory tab closed", { kind: target.kind });
  };

  return { openTab, relabel, close };
}
