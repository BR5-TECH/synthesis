/**
 * The status of an issue as a control: the options that both the property row
 * and a card offer (MIV-FR-VRXV), and the control of a card (DBR-FR-EGPC).
 */
import { useContext, useEffect, useRef, useState } from "react";

import type { FlowItem } from "../../../state/flowDocument";
import { boardDot, boardStatusWord, BoardStatusNamesContext, type BoardStatusNames } from "../boardStatus";
import type { ReadyEffect } from "../../../types/factory";
import { BoardStatus } from "../boardItems";
import type { ItemFacts } from "../items";
import { usePlanProperties, type PlanProperties } from "./context";
import { PropertyPicker, type PropertyOption, type PropertyPickerProps } from "./PropertyPicker";
import { PropertyProblem } from "./PropertyRow";

/** MIV-FR-ZFFS: what the option of the Ready status says. */
export function readyNote(effect: ReadyEffect | undefined): string | undefined {
  if (!effect?.approves) return undefined;
  return effect.startsRun ? "approves, and starts a run" : "approves";
}

/** Read what the status picker shows. */
export function openStatusPicker(plan: PlanProperties | null, itemId: string): void {
  plan?.readCatalog();
  plan?.readReadyEffect(itemId);
}

/** The picker of the status of an issue. */
export function statusPicker(
  plan: PlanProperties,
  item: FlowItem,
  facts: ItemFacts,
  names: BoardStatusNames,
): Pick<PropertyPickerProps, "options" | "onPick" | "status" | "onRetry"> {
  const tracker = facts.tracker?.facts;
  const current = tracker?.status ?? null;
  const effect = plan.readyEffect(item.id);
  const options: PropertyOption[] = (plan.catalog?.statuses ?? []).map((status) => ({
    id: status,
    label: status.toLowerCase(),
    selected: status === current,
    dot: (tracker && boardDot({ tracker: { ...tracker, state: "open", status } }, names)) ?? undefined,
    note: status === effect?.status ? readyNote(effect) : undefined,
  }));
  return {
    options,
    onPick: (option) => {
      // MIV-FR-ZFFS: the status that the item has can still approve it.
      if (option.id !== current || option.note) plan.setStatus(item.id, option.id);
    },
    ...listStatus(plan, plan.catalog?.statuses),
  };
}

/** Whether a list of the catalog is on its way, could not be read, or is here. */
export function listStatus(
  plan: PlanProperties,
  list: readonly unknown[] | null | undefined,
): Pick<PropertyPickerProps, "status" | "onRetry"> {
  if (list) return {};
  const failed = plan.catalogFailed || (plan.catalog !== null && !list);
  return { status: failed ? "failed" : "loading", onRetry: () => plan.readCatalog(true) };
}

/** DBR-FR-EGPC: the status of a card or a group, as a control in a GitHub plan. */
export function StatusControl({ item, facts, inert }: { item: FlowItem; facts: ItemFacts; inert: boolean }) {
  const plan = usePlanProperties();
  const names = useContext(BoardStatusNamesContext);
  const [open, setOpen] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  const hadFocus = useRef(false);
  const forbidden = plan?.forbidden === true;
  // MIV-FR-QJDF: a refused write takes the control away, so the card takes its focus.
  const card = useRef<HTMLElement | null>(null);
  useEffect(() => {
    if (!forbidden) card.current = button.current?.closest<HTMLElement>('[data-testid^="flow-item-"]') ?? null;
    else if (card.current?.contains(document.activeElement) === false && document.activeElement === document.body) {
      if (hadFocus.current) card.current.focus({ preventScroll: true });
    }
  }, [forbidden]);
  if (!plan || plan.forbidden || inert || facts.tracker?.facts.ref.kind !== "issue") {
    return <BoardStatus facts={facts} />;
  }
  const word = boardStatusWord({ tracker: facts.tracker.facts }) ?? "";
  const saving = plan.stateOf(item.id, "status")?.phase === "saving";
  return (
    <>
      <button
        ref={button}
        type="button"
        className="dm-status"
        data-card-control=""
        aria-label={`Status: ${word}. Change`}
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-busy={saving}
        data-testid="card-status-control"
        onFocus={() => (hadFocus.current = true)}
        // A removed control sends no blur in each engine, so only a real move clears it.
        onBlur={(e) => {
          if (e.relatedTarget) hadFocus.current = false;
        }}
        onClick={() => {
          if (!open) openStatusPicker(plan, item.id);
          setOpen(!open);
        }}
        // Enter and Space are the control's, and not the card's.
        onKeyDown={(e) => {
          if (e.key === "Enter" || e.key === " ") e.stopPropagation();
        }}
      >
        <BoardStatus facts={facts} />
      </button>
      {open && (
        <PropertyPicker
          {...statusPicker(plan, item, facts, names)}
          label="Status"
          anchor={button}
          onClose={(restoreFocus) => {
            setOpen(false);
            if (restoreFocus) button.current?.focus();
          }}
        />
      )}
    </>
  );
}

/** DBR-FR-EGPC: the failure or the conflict of the last status change, on the card. */
export function CardStatusProblem({ item }: { item: FlowItem }) {
  return <PropertyProblem itemId={item.id} field="status" name="Status" valueText={statusText} />;
}

export const statusText = (value: string | null) => (value === null ? "no status" : value.toLowerCase());
