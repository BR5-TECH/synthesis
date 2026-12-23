/**
 * MIV-FR-KKWN: one property of the issue view as a row: its name, its value,
 * and its picker. The row is one control under the values, so a value that
 * opens something stays a control of its own. MIV-FR-UBZD .. MIV-FR-EVBM: the
 * state of the last save shows in the row.
 */
import { useEffect, useRef, useState, type ReactNode } from "react";

import type { PropertyField, PropertyState } from "../../../state/delivery/propertyEdits";
import { Icon } from "../../icons";
import { usePlanProperties } from "./context";
import { PropertyPicker, type PropertyPickerProps } from "./PropertyPicker";

export interface PropertyRowProps {
  itemId: string;
  field: PropertyField;
  name: string;
  /** The value in words, for the accessible name. */
  text: string;
  /** The value, or null for an empty property. */
  children: ReactNode;
  /** What an empty property shows. */
  empty: string;
  /** Absent where the property cannot change. */
  picker?: Omit<PropertyPickerProps, "label" | "anchor" | "onClose">;
  onOpen?: () => void;
  disabled?: boolean;
  testId: string;
  /** A refusal that the application gives before it sends anything. */
  refusal?: string | null;
  /** How a conflict names a value of this property. */
  valueText?: (value: string | null) => string;
}

export function PropertyRow(props: PropertyRowProps) {
  const [open, setOpen] = useState(false);
  const row = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  const state = usePlanProperties()?.stateOf(props.itemId, props.field);
  const can = props.picker !== undefined;
  // MIV-FR-YPWK: the control goes away with a refused write, so the view takes its focus.
  const had = useRef(can);
  useEffect(() => {
    if (had.current && !can && document.activeElement === document.body) {
      row.current?.closest<HTMLElement>(".miv-sheet")?.focus({ preventScroll: true });
    }
    had.current = can;
  }, [can]);
  return (
    <div className="miv-field prop" data-testid={props.testId}>
      <div ref={row} className="prop__row" data-open={open} data-can={can}>
        {can && (
          <button
            ref={button}
            type="button"
            className="prop__hit"
            aria-label={`${props.name}: ${props.text}. Change`}
            aria-haspopup="listbox"
            aria-expanded={open}
            disabled={props.disabled}
            onClick={() => {
              if (!open) props.onOpen?.();
              setOpen(!open);
            }}
          />
        )}
        <span className="miv-field__label">{props.name}</span>
        <span className="prop__value">
          {props.children ?? <span className="miv-none">{props.empty}</span>}
        </span>
        <SaveMark state={state} chevron={can} />
      </div>
      <PropertyProblem itemId={props.itemId} field={props.field} name={props.name} valueText={props.valueText} inColumn />
      {props.refusal && (
        <div className="prop__problem" role="alert">
          {props.refusal}
        </div>
      )}
      {open && props.picker && (
        <PropertyPicker
          {...props.picker}
          label={props.name}
          anchor={row}
          onClose={(restoreFocus) => {
            setOpen(false);
            if (restoreFocus) button.current?.focus();
          }}
        />
      )}
    </div>
  );
}

/** MIV-FR-UBZD: `saving`, then `saved` for a short time, in place of the chevron. */
function SaveMark({ state, chevron }: { state: PropertyState | undefined; chevron: boolean }) {
  if (state?.phase === "saving") return <span className="prop__mark">saving</span>;
  return (
    <span className="prop__mark">
      {state?.phase === "saved" && (
        // The style takes the word away after its time, so no timer runs here.
        <span key={state.nonce} className="prop__saved">
          saved
        </span>
      )}
      {chevron && <Icon.Caret size={12} />}
    </span>
  );
}

const isOrAre = (name: string) => (/^(Assignees|Labels|References|Blockers)$/i.test(name) ? "are" : "is");

/** The controls of a problem go away with it, so the control of the property takes the focus. */
function keepFocus(control: HTMLElement): void {
  const near = control.closest(".prop")?.querySelector<HTMLElement>(".prop__hit");
  const card = control.closest('[data-testid^="flow-item-"]')?.querySelector<HTMLElement>('[data-testid="card-status-control"]');
  (near ?? card ?? control.closest<HTMLElement>(".miv-sheet"))?.focus({ preventScroll: true });
}

/** MIV-FR-YFKK / MIV-FR-EVBM: why the last save of a property did not happen, and the ways on. */
export function PropertyProblem({
  itemId,
  field,
  name,
  valueText = (value) => value ?? "no value",
  onSendAgain,
  inColumn = false,
}: Pick<PropertyRowProps, "itemId" | "field" | "name" | "valueText"> & {
  /** Takes the place of the last change, where the value of now is another one. */
  onSendAgain?: () => void;
  /** The column states a read-only token once, above its rows. */
  inColumn?: boolean;
}) {
  const plan = usePlanProperties();
  const again = onSendAgain ?? (() => plan?.sendAgain(itemId, field));
  const state = plan?.stateOf(itemId, field);
  if (plan && state?.phase === "forbidden") {
    if (inColumn) return null;
    return (
      <div className="prop__problem" role="alert" data-card-control="" data-phase="forbidden" data-testid={`property-problem-${field}`}>
        <span className="prop__reason">
          {name} {isOrAre(name)} not saved. This token cannot write to {plan.tracker}.
        </span>
        {plan.onChangeToken && (
          <button type="button" className="btn btn--default btn--sm" onClick={plan.onChangeToken}>
            Change token…
          </button>
        )}
      </div>
    );
  }
  if (plan && state?.phase === "saved" && state.notice) {
    return (
      <div className="prop__problem" role="alert" data-card-control="" data-phase="notice" data-testid={`property-problem-${field}`}>
        <span className="prop__reason">{state.notice}</span>
      </div>
    );
  }
  if (!plan || (state?.phase !== "failed" && state?.phase !== "conflict")) return null;
  return (
    <div className="prop__problem" role="alert" data-card-control="" data-phase={state.phase} data-testid={`property-problem-${field}`}>
      {state.phase === "failed" ? (
        <>
          <span className="prop__reason">
            {name} {isOrAre(name)} not saved. {state.message}
          </span>
          <button type="button" className="btn btn--default btn--sm" onClick={(e) => {
              keepFocus(e.currentTarget);
              again();
            }}>
            Retry
          </button>
        </>
      ) : (
        <>
          <span className="prop__reason">
            {plan.tracker} has {valueText(state.current)}.
          </span>
          <button type="button" className="btn btn--default btn--sm" onClick={(e) => {
              keepFocus(e.currentTarget);
              plan.keepTracker(itemId, field);
            }}>
            Keep {plan.tracker}
          </button>
          <button type="button" className="btn btn--default btn--sm" onClick={(e) => {
              keepFocus(e.currentTarget);
              again();
            }}>
            Set {valueText(state.wanted)}
          </button>
        </>
      )}
    </div>
  );
}
