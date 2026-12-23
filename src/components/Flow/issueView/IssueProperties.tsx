/**
 * MIV-FR-VHDP / MIV-FR-NBHF: the properties of the issue view: one row for
 * each property, its name before its value, in a fixed order. A property that
 * does not apply to the item or to the source is absent.
 */
import { useContext, useState, type ReactNode } from "react";

import {
  allowedKinds,
  findItem,
  inLineage,
  isContainerKind,
  type FlowItem,
  type FlowItemKind,
} from "../../../state/flowDocument";
import { Icon } from "../../icons";
import { typeChip } from "../../../artifactTypes";
import { BoardStatus } from "../boardItems";
import { boardStatusWord, BoardStatusNamesContext } from "../boardStatus";
import { optionLabel, referenceLabel } from "../geometry";
import { kindLabel } from "../kindGlyphs";
import { DraftSection, FootprintSection, ISSUE_LOOK } from "../panelSections";
import { usePlanProperties } from "../properties/context";
import type { PropertyOption } from "../properties/PropertyPicker";
import { PropertyRow } from "../properties/PropertyRow";
import { listStatus, statusPicker, statusText } from "../properties/StatusControl";
import type { IssueViewProps } from "./IssueView";

/** One field of the properties that is no property row: its name, and its content beside it. */
export function SideField({ label, children, testId }: { label: string; children: ReactNode; testId?: string }) {
  return (
    <section className="miv-field" aria-label={label} data-testid={testId}>
      <h3 className="miv-field__label">{label}</h3>
      <div className="miv-field__value">{children}</div>
    </section>
  );
}

const choices = (names: readonly string[], held: readonly string[]): PropertyOption[] => {
  const has = (name: string) => held.some((h) => h.toLowerCase() === name.toLowerCase());
  // A value that the list does not hold any more can still be taken away.
  const gone = held.filter((h) => !names.some((n) => n.toLowerCase() === h.toLowerCase()));
  return [...gone, ...names].map((name) => ({ id: name, label: name, selected: has(name) }));
};

const words = (list: readonly string[], none: string) => (list.length === 0 ? none : list.join(", "));

export function IssueProperties(props: IssueViewProps) {
  const { doc, item, facts, inert, handlers } = props;
  const plan = usePlanProperties();
  const statusNames = useContext(BoardStatusNamesContext);
  const leaf = !isContainerKind(item.kind);
  const tracker = facts.tracker?.facts;
  const isIssue = tracker?.ref.kind === "issue";
  // MIV-FR-QJDF: a property of the tracker changes only where the token can write.
  const remote = plan !== null && !plan.forbidden;
  const inTracker = facts.tracker !== undefined;
  const editable = inTracker ? remote : true;
  const row = { itemId: item.id, disabled: inert };
  const readCatalog = () => plan?.readCatalog();

  const statusWord = boardStatusWord({ tracker, state: facts.state?.state });
  const kinds = allowedKinds(doc, item.id).filter((k) => k === item.kind || (props.kindFilter?.(k) ?? true));

  return (
    <div className="miv-props" data-testid="miv-side">
      {plan?.forbidden && inTracker && (
        <div className="prop__problem prop__problem--column" role="status" data-testid="properties-read-only">
          <span className="prop__reason">This token cannot write to {plan.tracker}.</span>
          {plan.onChangeToken && (
            <button type="button" className="btn btn--default btn--sm" onClick={plan.onChangeToken}>
              Change token…
            </button>
          )}
        </div>
      )}
      <fieldset className="miv-side__fields" disabled={inert}>
        {statusWord !== null && (
          <PropertyRow
            {...row}
            field="status"
            name="Status"
            testId="miv-field-status"
            text={statusWord}
            empty="Set status…"
            valueText={statusText}
            onOpen={readCatalog}
            picker={isIssue && plan && remote ? statusPicker(plan, item, facts, statusNames) : undefined}
          >
            {isIssue && !tracker.status ? null : <BoardStatus facts={facts} />}
          </PropertyRow>
        )}
        {isIssue && <TrackerRows {...props} />}
        <PropertyRow
          {...row}
          field="kind"
          name="Kind"
          testId="miv-field-kind"
          text={kindLabel(item.kind)}
          empty=""
          valueText={(kind) => (kind === null ? "no kind" : kindLabel(kind as FlowItemKind).toLowerCase())}
          picker={
            editable && kinds.length > 1
              ? {
                  options: kinds.map((k) => ({ id: k, label: kindLabel(k), selected: k === item.kind })),
                  onPick: (o) => {
                    if (o.id !== item.kind) handlers.onKind(o.id as FlowItemKind);
                  },
                }
              : undefined
          }
        >
          {kindLabel(item.kind)}
        </PropertyRow>
        {item.kind !== "milestone" && <BlockedByRow {...props} editable={editable} />}
        <ReferencesRow {...props} />
        {item.kind === "milestone" && (
          <SideField label="Due" testId="miv-field-due">
            <input
              id={`flow-due-${item.id}`}
              className={ISSUE_LOOK.control("flow-input")}
              type="date"
              aria-label="Due"
              disabled={inert}
              value={item.due ?? ""}
              onChange={(e) => handlers.onDue(e.target.value)}
            />
          </SideField>
        )}
        {leaf && (
          <>
            <DraftSection
              doc={doc}
              item={item}
              state={facts.state}
              inert={inert}
              creating={props.creating}
              look={ISSUE_LOOK}
              handlers={handlers}
              className="miv-field"
            />
            <FootprintSection
              item={item}
              treeLoaded={props.treeLoaded}
              inert={inert}
              look={ISSUE_LOOK}
              handlers={handlers}
              className="miv-field"
            />
          </>
        )}
        {props.parts.specs}
      </fieldset>
    </div>
  );
}

/** MIV-FR-NBHF: the assignees, the labels, and the milestone of an issue of a GitHub plan. */
function TrackerRows({ doc, item, facts, inert }: IssueViewProps) {
  const plan = usePlanProperties();
  const tracker = facts.tracker?.facts;
  if (!tracker) return null;
  const can = plan !== null && !plan.forbidden;
  const row = { itemId: item.id, disabled: inert, onOpen: () => plan?.readCatalog() };
  const assignees = tracker.assignees ?? [];
  const labels = tracker.labels ?? [];
  const milestones = doc.items.filter((i) => i.kind === "milestone");
  const nameOf = (id: string | null) =>
    id === null ? null : (milestones.find((m) => m.id === id)?.name || "Unnamed");
  const milestone = nameOf(tracker.milestoneItemId ?? null);
  const known = plan?.catalog?.labels;
  return (
    <>
      <PropertyRow
        {...row}
        field="assignees"
        name="Assignees"
        testId="miv-field-assignees"
        text={words(assignees, "nobody")}
        empty={can ? "Assign…" : "None"}
        picker={
          can
            ? {
                multiple: true,
                filter: "Filter people",
                options: choices(plan.catalog?.assignees ?? [], assignees),
                onPick: (o) => (o.selected ? plan.setAssignees(item.id, [], [o.id]) : plan.setAssignees(item.id, [o.id], [])),
                ...listStatus(plan, plan.catalog?.assignees),
              }
            : undefined
        }
      >
        {assignees.length === 0
          ? null
          : assignees.map((login) => (
              <span key={login} className="prop__person" title={login}>
                <span className="prop__initial" aria-hidden="true">
                  {login.charAt(0).toUpperCase()}
                </span>
                {login}
              </span>
            ))}
      </PropertyRow>
      <PropertyRow
        {...row}
        field="labels"
        name="Labels"
        testId="miv-field-labels"
        text={words(labels, "none")}
        empty={can ? "Add label…" : "None"}
        picker={
          can
            ? {
                multiple: true,
                filter: "Filter or create a label",
                options: choices(known ?? [], labels),
                onPick: (o) => (o.selected ? plan.setLabels(item.id, [], [o.id]) : plan.setLabels(item.id, [o.id], [])),
                // MIV-FR-XAKT: only a list that was read shows that a name is new.
                createLabel: (text) =>
                  known && ![...known, ...labels].some((l) => l.toLowerCase() === text.toLowerCase())
                    ? `Create label "${text}"`
                    : null,
                onCreate: (text) => plan.createLabel(item.id, text),
                ...listStatus(plan, known),
              }
            : undefined
        }
      >
        {labels.length === 0
          ? null
          : labels.map((label) => (
              <span key={label} className="prop__chip" title={label}>
                {label}
              </span>
            ))}
      </PropertyRow>
      <PropertyRow
        {...row}
        field="milestone"
        name="Milestone"
        testId="miv-field-milestone"
        text={milestone ?? "none"}
        empty={can ? "Set milestone…" : "None"}
        valueText={(id) => nameOf(id) ?? "no milestone"}
        picker={
          can
            ? {
                options: [
                  ...milestones.map((m) => ({
                    id: m.id,
                    label: m.name || "Unnamed",
                    selected: m.id === tracker.milestoneItemId,
                  })),
                  { id: "", label: "No milestone", selected: !tracker.milestoneItemId },
                ],
                onPick: (o) => {
                  if (!o.selected) plan.setMilestone(item.id, o.id === "" ? null : o.id);
                },
              }
            : undefined
        }
      >
        {milestone === null ? null : (
          <span className="prop__text" title={milestone}>
            {milestone}
          </span>
        )}
      </PropertyRow>
    </>
  );
}

/** MIV-FR-VRSS / MIV-FR-PGEC: the blockers, which are `blocks` edges of the plan. */
function BlockedByRow(props: IssueViewProps & { editable: boolean }) {
  const { doc, item, facts, handlers } = props;
  const [refusal, setRefusal] = useState<string | null>(null);
  const blockers = doc.edges
    .filter((e) => e.type === "blocks" && e.to === item.id)
    .map((e) => findItem(doc, e.from))
    .filter((i): i is FlowItem => i !== undefined);
  const external = facts.tracker?.facts.externalBlockers ?? [];
  const address = (id: string) => {
    const number = props.numberOf(id);
    return number === undefined ? "" : `#${number}`;
  };
  const named = (i: FlowItem) => `${address(i.id)} ${i.name || "Unnamed"}`.trim();
  const candidates = doc.items.filter(
    (i) => i.kind !== "milestone" && i.id !== item.id && !inLineage(doc, i.id, item.id),
  );
  return (
    <PropertyRow
      itemId={item.id}
      disabled={props.inert}
      field="blockedBy"
      name="Blocked by"
      testId="miv-field-blocked"
      text={words([...blockers.map(named), ...external.map((b) => `#${b.number} ${b.title}`)], "nothing")}
      empty="Nothing"
      refusal={refusal}
      onOpen={() => setRefusal(null)}
      picker={
        props.editable
          ? {
              multiple: true,
              filter: "Filter plan items",
              options: candidates.map((i) => ({
                id: i.id,
                label: i.name || "Unnamed",
                note: address(i.id),
                selected: blockers.some((b) => b.id === i.id),
              })),
              onPick: (o) => setRefusal(handlers.onBlocker(o.id, !o.selected)),
            }
          : undefined
      }
    >
      {blockers.length + external.length === 0 ? null : (
        <>
          {blockers.map((b) => (
            <button
              key={b.id}
              type="button"
              className="prop__chip prop__chip--link"
              aria-label={`Open ${named(b)}`}
              title={named(b)}
              onClick={() => props.onShowItem(b.id)}
            >
              {named(b)}
            </button>
          ))}
          {external.map((b) => (
            <button
              key={`external-${b.number}`}
              type="button"
              className="prop__chip prop__chip--link"
              aria-label={`Open #${b.number} ${b.title} on GitHub`}
              title={`#${b.number} ${b.title}`}
              onClick={() => props.onOpenTracker(b.url)}
            >
              #{b.number} {b.title}
              <Icon.ExternalLink size={12} />
            </button>
          ))}
        </>
      )}
    </PropertyRow>
  );
}

/** MIV-FR-KKWN / FLO-FR-10 / FLO-FR-12: the documents that the item refers to. */
function ReferencesRow({ item, references, artifacts, inert, handlers }: IssueViewProps) {
  const held = new Set(item.artifactIds ?? []);
  const lost = references.filter((r) => r.state === "unresolved" || !artifacts.some((a) => a.id === r.id));
  return (
    <PropertyRow
      itemId={item.id}
      disabled={inert}
      field="references"
      name="References"
      testId="miv-field-references"
      text={words(references.map(referenceLabel), "none")}
      empty="Add reference…"
      picker={{
        multiple: true,
        filter: "Filter documents",
        options: [
          ...lost.map((r) => ({ id: r.id, label: referenceLabel(r), selected: true })),
          ...artifacts.map((a) => ({
            id: a.id,
            label: optionLabel(a),
            note: typeChip(a.artifactType),
            selected: held.has(a.id),
          })),
        ],
        onPick: (o) => (o.selected ? handlers.onRemoveReference(o.id) : handlers.onAddReference(o.id)),
      }}
    >
      {references.length === 0
        ? null
        : references.map((ref) =>
            ref.state === "resolved" ? (
              <button
                key={ref.id}
                type="button"
                className="prop__chip prop__chip--link"
                aria-label={`Open ${ref.artifact.displayName}`}
                title={ref.artifact.path}
                onClick={() => handlers.onOpenReference(ref.artifact)}
              >
                {ref.artifact.displayName}
              </button>
            ) : (
              <span
                key={ref.id}
                className="prop__chip"
                title={ref.id}
                {...(ref.state === "unresolved" ? { "data-testid": "flow-ref-unresolved" } : {})}
              >
                {ref.state === "unresolved" ? `unresolved: ${ref.id}` : ref.id}
              </span>
            ),
          )}
    </PropertyRow>
  );
}
