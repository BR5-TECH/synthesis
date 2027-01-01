/**
 * The HLD panel (`HPN-hld-panel.md`): the vertical-panel surface with the
 * headings of each HLD document and the gaps of the project.
 *
 * The headings of the document in the active Editor tab come from its buffer,
 * through `activeHldEditor.ts`. Each other heading comes from the HLD index.
 */
import { useEffect, useMemo, useState, useSyncExternalStore } from "react";

import { logInfo } from "../../logging";
import { useProjectAgents } from "../../state/agentRegistry";
import type { EditSessionStore } from "../../state/editSessions";
import { refreshHldIndex, useHldIndexStatus } from "../../state/hldIndex";
import {
  noteActiveHldDocument,
  setHldPanelText,
  setHldPanelView,
  useHldPanelState,
  type HldPanelView,
} from "../../state/hldPanel";
import { useActiveHldEditor } from "../Editor/hld/activeHldEditor";
import { useHldProject } from "../Editor/hld/useHldProject";
import type { OutlineEntry } from "../Editor/outline";
import { Icon } from "../icons";
import { OverflowMenu } from "../OverflowMenu";
import { EMPTY_BODY_CLASS, PanelEmptyState } from "../PanelEmptyState";
import { SelectorRow, type SelectorPosition } from "../SelectorRow";
import { GapsView } from "./GapsView";
import { gapCount, gapGroups } from "./gapsModel";
import { HldConversionDialog } from "./HldConversionDialog";
import { bufferRows, hldDocuments, markedRow, needleOf } from "./outlineModel";
import { OutlineView } from "./OutlineView";
import { PanelMessage } from "./PanelBody";

export interface HldPanelProps {
  sessions: EditSessionStore;
  /** HPN-FR-JMIO: open the Factory section of the project settings. */
  onAddHldFile: () => void;
}

const NO_ENTRIES: readonly OutlineEntry[] = [];
const noSubscription = () => () => {};
const noEntries = () => NO_ENTRIES;

export function HldPanel({ sessions, onAddHldFile }: HldPanelProps) {
  const { view, text, expanded } = useHldPanelState();
  const project = useHldProject({
    index: true,
    enabled: (index) => index.files.length > 0,
    agents: useProjectAgents(),
    sessions,
  });
  const status = useHldIndexStatus();
  const active = useActiveHldEditor();
  const entries = useSyncExternalStore(
    active?.headings.subscribe ?? noSubscription,
    active?.headings.getSnapshot ?? noEntries,
  );
  const [converting, setConverting] = useState(false);

  // HPN-FR-DTEC: the document of the active Editor tab expands one time.
  const activePath = active?.path ?? null;
  useEffect(() => noteActiveHldDocument(activePath), [activePath]);

  const { index, gaps, plan, state } = project;
  // The surface gives the ranges and the headings of the same text, so the two are read together.
  const ranges = useMemo(() => active?.ranges() ?? [], [active, entries]);
  const documents = useMemo(
    () => hldDocuments(index.files, active && { path: active.path, rows: bufferRows(entries, ranges) }),
    [index, active, entries, ranges],
  );
  const groups = useMemo(
    () => gapGroups(gaps.data, index, (id) => plan.data?.byId.get(id)?.name ?? id, state.data?.shelf),
    [gaps.data, index, plan.data, state.data],
  );
  const count = gapCount(groups);
  const needle = needleOf(text);
  const empty = index.files.length === 0;

  const positions: SelectorPosition<HldPanelView>[] = [
    { value: "outline", tag: "Outline", title: "Outline" },
    { value: "gaps", tag: count > 0 ? `Gaps ${count}` : "Gaps", title: count > 0 ? `Gaps: ${count}` : "Gaps" },
  ];
  const label = view === "outline" ? "Filter headings" : "Filter gaps";

  return (
    <div className="hld-panel" data-testid="hld-panel">
      <div className="panel-header">
        <span className="panel-header__title">HLD</span>
        {index.legacyIds && (
          <OverflowMenu
            floating
            label="HLD panel actions"
            entries={[{ label: "Convert HLD IDs…", onSelect: () => setConverting(true) }]}
          />
        )}
      </div>
      {/* SNV-FR-60: a panel with nothing to list has nothing to narrow. */}
      {!empty && (
        <div className="panel-controls">
          <div className="search-input" style={{ height: 24 }}>
            <Icon.Search size={12} />
            <input
              placeholder={`${label}…`}
              aria-label={label}
              value={text}
              onChange={(e) => setHldPanelText(e.target.value)}
            />
          </div>
          <SelectorRow label="HLD view" positions={positions} value={view} onChange={setHldPanelView} />
        </div>
      )}
      {empty && status === "reading" && <PanelMessage>Reading the HLD…</PanelMessage>}
      {empty && status === "failed" && (
        <PanelMessage action={{ label: "Try again", run: refreshHldIndex }}>The HLD could not be read.</PanelMessage>
      )}
      {empty && status === "ready" && (
        <div className={EMPTY_BODY_CLASS}>
          <PanelEmptyState
            line="No HLD yet."
            action={{
              label: "Add HLD file…",
              icon: <Icon.Plus size={12} />,
              onClick: () => {
                logInfo(["frontend"], "hld files setting opened from the hld panel", {});
                onAddHldFile();
              },
            }}
          >
            An HLD says what the product must be when it is done. Write it in your own form, or ask{" "}
            {project.planner ?? "an agent"} to write it with you.
          </PanelEmptyState>
        </div>
      )}
      {!empty && view === "outline" && (
        <OutlineView
          project={project}
          active={active}
          documents={documents}
          marked={active ? markedRow(documents.find((d) => d.path === active.path)?.rows ?? [], ranges, active.selected) : null}
          expanded={expanded}
          needle={needle}
        />
      )}
      {!empty && view === "gaps" && (
        <GapsView
          project={project}
          active={active}
          groups={groups}
          needle={needle}
          documentName={(path) => (documents.length > 1 ? (documents.find((d) => d.path === path)?.name ?? null) : null)}
        />
      )}
      {/* Outside the condition: a done conversion removes the menu, and the dialog shows its result. */}
      {converting && <HldConversionDialog onClose={() => setConverting(false)} />}
    </div>
  );
}
