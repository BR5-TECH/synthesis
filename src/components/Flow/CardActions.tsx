/**
 * DBR-FR-BIEZ: the two icon controls that the hover of a card or a group, and
 * the focus in it, show: **Discuss**, and the actions on the item.
 */
import type { FlowItem } from "../../state/flowDocument";
import { Icon } from "../icons";
import { copyIssueLink } from "../NewArtifactWorkspace/copyIssueLink";
import { OverflowMenu } from "../OverflowMenu";
import type { ItemFacts, ItemHandlers } from "./items";

export function CardActions({
  item,
  facts,
  inert,
  handlers,
}: {
  item: FlowItem;
  facts: ItemFacts;
  inert: boolean;
  handlers: ItemHandlers;
}) {
  const { onDiscuss, onRemove } = handlers;
  if (!onDiscuss && !onRemove) return null;
  const ref = facts.tracker?.facts.ref;
  const entries = [
    ...(ref?.kind === "issue"
      ? [{ label: "Copy link", onSelect: () => void copyIssueLink(ref.number, ref.url) }]
      : []),
    ...(onRemove && !inert ? [{ label: "Remove from the plan…", danger: true, onSelect: onRemove }] : []),
  ];
  return (
    // The keys of these controls are theirs, and not the card's.
    <span className="dm-card__actions" data-card-control="" onKeyDown={(e) => e.stopPropagation()}>
      {onDiscuss && (
        <button
          type="button"
          className="btn btn--ghost btn--sm btn--icon dm-card__action"
          aria-label={`Discuss ${item.name}`}
          title="Discuss"
          onClick={onDiscuss}
        >
          <Icon.Comment size={12} />
        </button>
      )}
      {entries.length > 0 && (
        <OverflowMenu label="More actions" entries={entries} toggleClassName="dm-card__action" floating />
      )}
    </span>
  );
}
