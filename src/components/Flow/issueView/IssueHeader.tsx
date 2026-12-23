/**
 * MIV-FR-POMI: the header of the issue view: what the item is, and the
 * controls of the view. Each control is an icon with a tooltip.
 */
import { useRef, type ReactNode } from "react";

import type { FlowItem } from "../../../state/flowDocument";
import { copyIssueLink } from "../../NewArtifactWorkspace/copyIssueLink";
import { Icon } from "../../icons";
import { OverflowMenu, type OverflowMenuEntry } from "../../OverflowMenu";
import { BoardAddress, BoardStatus, KindChip } from "../boardItems";
import type { ItemFacts } from "../items";
import { FIELD_WORDS, LOCAL_FIELDS, type PropertyField } from "../../../state/delivery/propertyEdits";
import { usePlanProperties } from "../properties/context";

const ICON_BUTTON = "btn btn--ghost btn--sm btn--icon miv-icon";

/** MIV-FR-CGYO: the status and the milestone of the item, in one line. */
export function PropertiesSummary({ facts, milestone }: { facts: ItemFacts; milestone: string | null }) {
  return (
    <>
      <BoardStatus facts={facts} />
      {milestone !== null && <span className="miv-summary__milestone">{milestone}</span>}
    </>
  );
}

const FIELDS: readonly PropertyField[] = [
  "status",
  "assignees",
  "labels",
  "milestone",
  "kind",
  "blockedBy",
  "references",
  "title",
  "description",
  "due",
  "draft",
  "footprint",
];

/** MIV-FR-ODWE: what happens to the last change of the item. */
function SaveText({ itemId }: { itemId: string }) {
  const plan = usePlanProperties();
  let saving: PropertyField | null = null;
  let saved: { field: PropertyField; nonce: number } | null = null;
  const failed: string[] = [];
  for (const field of FIELDS) {
    const state = plan?.stateOf(itemId, field);
    if (state?.phase === "failed" || state?.phase === "conflict" || state?.phase === "forbidden") failed.push(FIELD_WORDS[field]);
    if (state?.phase === "saving") saving = field;
    if (state?.phase === "saved" && state.nonce > (saved?.nonce ?? 0)) saved = { field, nonce: state.nonce };
  }
  const to = (field: PropertyField) => (LOCAL_FIELDS.has(field) ? "" : ` to ${plan?.tracker}`);
  return (
    <span className="miv-head__save" role="status" data-testid="miv-save-state">
      {saving !== null ? (
        `Saving${to(saving)}…`
      ) : failed.length > 0 ? (
        // MIV-FR-ODWE: also where the row of the property does not show.
        <span className="miv-head__failed">{`Not saved: ${failed.join(", ")}`}</span>
      ) : saved !== null ? (
        <span key={saved.nonce} className="prop__saved">{`Saved${to(saved.field)}`}</span>
      ) : null}
    </span>
  );
}

export interface IssueHeaderProps {
  item: FlowItem;
  facts: ItemFacts;
  /** MIV-FR-CGYO: the name of the milestone that holds the item. */
  milestone: string | null;
  /** MIV-FR-POMI: the claim, retry, or graduate action. */
  actions?: ReactNode;
  inert: boolean;
  /** MIV-FR-HIHD: absent where no item comes before or after. */
  onPrevious?: () => void;
  onNext?: () => void;
  propertiesShown: boolean;
  onToggleProperties: () => void;
  /** MIV-FR-UQFX: absent where the host has no discussion of the item. */
  discussion?: { shown: boolean; count: number; onToggle: () => void };
  onOpenTracker: (url: string) => void;
  onShowOnMap: () => void;
  onRemove: () => void;
  onClose: () => void;
}

export function IssueHeader(props: IssueHeaderProps) {
  const { item, facts, discussion } = props;
  const propertiesToggle = useRef<HTMLButtonElement>(null);
  const ref = facts.tracker?.facts.ref;
  // MIV-FR-PVSL: the actions on the item.
  const entries: OverflowMenuEntry[] = [
    ...(ref?.kind === "issue"
      ? [{ label: "Copy link", onSelect: () => void copyIssueLink(ref.number, ref.url) }]
      : []),
    { label: "Show on the map", onSelect: props.onShowOnMap },
    ...(props.inert ? [] : [{ label: "Remove from the plan…", danger: true, onSelect: props.onRemove }]),
  ];
  const count = discussion?.count ?? 0;
  return (
    <div className="miv-head">
      {item.kind === "milestone" ? (
        <Icon.Flag size={14} className="icon dm-lane__flag" aria-label="Milestone" />
      ) : (
        <KindChip kind={item.kind} />
      )}
      {facts.tracker && (
        <span className="miv-head__ref">
          <BoardAddress
            repository={facts.tracker.repository}
            tracker={facts.tracker.facts}
            onOpen={props.onOpenTracker}
            mark
          />
        </span>
      )}
      {!props.propertiesShown && (
        <button
          type="button"
          className="miv-summary"
          title="Show properties"
          data-testid="miv-summary"
          onClick={() => {
            // The summary goes away, so its toggle takes the focus.
            propertiesToggle.current?.focus();
            props.onToggleProperties();
          }}
        >
          <PropertiesSummary facts={facts} milestone={props.milestone} />
        </button>
      )}
      <SaveText itemId={item.id} />
      <span className="miv-head__actions">
        {props.actions}
        <button
          type="button"
          className={ICON_BUTTON}
          aria-label="Previous item"
          title="Previous item"
          // Not `disabled`: a control that loses the focus would leave the keyboard nowhere.
          aria-disabled={!props.onPrevious}
          onClick={props.onPrevious}
        >
          <Icon.CaretUp size={14} />
        </button>
        <button
          type="button"
          className={ICON_BUTTON}
          aria-label="Next item"
          title="Next item"
          aria-disabled={!props.onNext}
          onClick={props.onNext}
        >
          <Icon.Caret size={14} />
        </button>
        <span className="miv-head__divider" aria-hidden="true" />
        <button
          type="button"
          ref={propertiesToggle}
          className={`${ICON_BUTTON} dds-discussion-toggle`}
          aria-label="Properties"
          title={props.propertiesShown ? "Hide properties" : "Show properties"}
          aria-pressed={props.propertiesShown}
          onClick={props.onToggleProperties}
        >
          <Icon.Sliders size={14} />
        </button>
        {discussion && (
          <button
            type="button"
            className={`${ICON_BUTTON} miv-icon--count dds-discussion-toggle`}
            aria-label={
              count === 0 ? "Discussion" : `Discussion, ${count} ${count === 1 ? "message" : "messages"}`
            }
            title={discussion.shown ? "Hide discussion" : "Show discussion"}
            aria-pressed={discussion.shown}
            onClick={discussion.onToggle}
          >
            <Icon.Comment size={14} />
            {count > 0 && <span className="miv-icon__count">{count}</span>}
          </button>
        )}
        <OverflowMenu label="More actions" entries={entries} toggleClassName="miv-icon" />
        <button type="button" className={ICON_BUTTON} aria-label="Close" title="Close" onClick={props.onClose}>
          <Icon.X size={14} />
        </button>
      </span>
    </div>
  );
}
