import { Fragment, useEffect, useLayoutEffect, useRef, type ReactNode } from "react";

import { leadingSetting, settingDef } from "../../settingsCatalog";
import { markedParts } from "../../settingsSearch";
import { parseSectionAddress } from "../../settingsWindow";
import { useSectionFrame, useSettingsView } from "./settingsView";

/**
 * The parts a section of the Settings window is built from
 * (`../../../specifications/ui/SWN-settings-windows.md` SWN-FR-RTLA,
 * SWN-FR-WNIG): a card, a row in it for each setting, and a disclosure for an
 * explanation that is longer than a note.
 */

/** SES-FR-TXUQ: a label, with the parts that match the query marked. */
export function MarkedText({ text, words }: { text: string; words: ReadonlyArray<string> }) {
  if (words.length === 0) return <>{text}</>;
  return (
    <>
      {markedParts(text, words).map((part, i) =>
        part.marked ? <mark key={i}>{part.text}</mark> : <Fragment key={i}>{part.text}</Fragment>,
      )}
    </>
  );
}

/**
 * The control of a row that takes the focus: the chosen one of a group, then the
 * field of the setting, and an action such as Reset only where there is no field.
 */
const FOCUS_ORDER = [
  "input:checked:not(:disabled), [aria-checked='true']:not(:disabled)",
  "input:not(:disabled), select:not(:disabled), textarea:not(:disabled)",
  "button:not(:disabled)",
];

function focusTarget(row: HTMLElement): HTMLElement | null {
  for (const selector of FOCUS_ORDER) {
    const found = row.querySelector<HTMLElement>(selector);
    if (found) return found;
  }
  return null;
}

export interface SettingsRowProps {
  /** The address of the setting, for example `global/isolation:cpus`. */
  setting: string;
  /** The id of the one control that the label names. */
  htmlFor?: string;
  /** The id the label itself takes, for a group that names it. */
  labelId?: string;
  /** A note that depends on the state. Without it the row shows the catalog's. */
  note?: ReactNode;
  noteId?: string;
  /** SWN-FR-RTLA: the control needs the width, so it stands below the label. */
  wide?: boolean;
  /** An error, a refusal, or a status of this setting, below the row. */
  below?: ReactNode;
  testId?: string;
  children?: ReactNode;
}

export function SettingsRow({
  setting,
  htmlFor,
  labelId,
  note,
  noteId,
  wide = false,
  below,
  testId,
  children,
}: SettingsRowProps) {
  const address = parseSectionAddress(setting);
  const item = address?.item ?? "";
  const def = address ? settingDef(address.scope, address.section, item) : null;
  const { words, focus, onFocusHandled } = useSettingsView();
  const { shown, register, isPresent } = useSectionFrame();
  const row = useRef<HTMLDivElement>(null);

  useLayoutEffect(() => register(item), [register, item]);

  // SES-FR-YVEZ, SES-FR-MYIA: this row was asked for, or it holds the control
  // that shows the setting that was. A control that still loads is disabled, so
  // each render tries again until one takes the focus. Which rows are present
  // is known only here, after every row of the section registered itself.
  const reached = useRef<number | null>(null);
  useEffect(() => {
    const own = row.current;
    if (!focus || !address || !own) return;
    if (focus.scope !== address.scope || focus.section !== address.section) return;
    if (leadingSetting(focus.scope, focus.section, focus.item, isPresent) !== item) return;
    if (reached.current !== focus.nonce) {
      reached.current = focus.nonce;
      own.scrollIntoView?.({ block: "center" });
      own.dataset.marked = "true";
      // The row holds the focus until a control of it can take it.
      own.focus({ preventScroll: true });
    } else if (document.activeElement !== own) {
      // The author moved on while the control was still disabled.
      onFocusHandled();
      return;
    }
    const target = focusTarget(own);
    if (!target) return;
    target.focus({ preventScroll: true });
    onFocusHandled();
  });

  if (!def) return null;
  const Label = htmlFor ? "label" : "span";
  const text = note === undefined ? def.note : note;
  return (
    <div
      ref={row}
      className="set-row"
      tabIndex={-1}
      data-setting={setting}
      data-testid={testId}
      data-wide={wide || undefined}
      hidden={shown !== null && !shown.has(item)}
      onBlur={(event) => {
        if (!event.currentTarget.contains(event.relatedTarget)) {
          delete event.currentTarget.dataset.marked;
        }
      }}
    >
      <div className="set-row__main">
        <div className="set-row__text">
          <Label className="set-row__label" id={labelId} {...(htmlFor ? { htmlFor } : {})}>
            <MarkedText text={def.label} words={shown === null ? [] : words} />
          </Label>
          {text && (
            <span className="set-row__note" id={noteId} data-testid={noteId}>
              {text}
            </span>
          )}
        </div>
        {children && <div className="set-row__control">{children}</div>}
      </div>
      {below && <div className="set-row__below">{below}</div>}
    </div>
  );
}

/** A card of rows, with an optional title and one action beside it. */
export function SettingsCard({
  title,
  action,
  testId,
  children,
}: {
  title?: string;
  action?: ReactNode;
  testId?: string;
  children: ReactNode;
}) {
  return (
    <section className="set-card" data-testid={testId}>
      {(title || action) && (
        <div className="set-card__head">
          {title && <h3 className="set-card__title">{title}</h3>}
          {action}
        </div>
      )}
      <div className="set-card__body">{children}</div>
    </section>
  );
}

/** SWN-FR-WNIG: a longer explanation, closed until the author opens it. */
export function SettingsMore({
  summary,
  textId,
  testId,
  children,
}: {
  summary: string;
  /** The id of the explanation, for a control that it describes. */
  textId?: string;
  testId?: string;
  children: ReactNode;
}) {
  return (
    <details className="set-more" data-testid={testId}>
      <summary>{summary}</summary>
      <div className="set-more__text" id={textId}>
        {children}
      </div>
    </details>
  );
}

/** A short list of exclusive choices, as native radio buttons. */
export function SettingsSegments<T extends string>({
  name,
  label,
  value,
  choices,
  disabled = false,
  testId,
  onChange,
}: {
  name: string;
  /** The accessible name of the group. */
  label: string;
  value: T | null;
  choices: ReadonlyArray<{ value: T; label: string; disabled?: boolean }>;
  disabled?: boolean;
  testId?: string;
  onChange: (value: T) => void;
}) {
  return (
    <div className="set-segments" role="radiogroup" aria-label={label} data-testid={testId}>
      {choices.map((choice) => (
        <label key={choice.value} className="set-segments__choice">
          <input
            type="radio"
            name={name}
            value={choice.value}
            checked={value === choice.value}
            disabled={disabled || choice.disabled}
            onChange={() => onChange(choice.value)}
          />
          <span>{choice.label}</span>
        </label>
      ))}
    </div>
  );
}

/** An error of a setting or a section. */
export function SettingsError({ children, testId }: { children: ReactNode; testId?: string }) {
  return (
    <p className="set-error" role="alert" data-testid={testId}>
      {children}
    </p>
  );
}

/**
 * A slider with its value beside it. The value shown follows the drag, and
 * `onCommit` runs once, when the drag or the key press ends.
 */
export function SettingsRange({
  id,
  value,
  text,
  valueText = text,
  min,
  max,
  step = 1,
  disabled = false,
  describedBy,
  onChange,
  onCommit,
}: {
  id: string;
  value: number;
  /** The value as the author reads it. */
  text: string;
  /** The value as assistive technology says it, where it differs. */
  valueText?: string;
  min: number;
  max: number;
  step?: number;
  disabled?: boolean;
  describedBy?: string;
  onChange: (value: number) => void;
  onCommit: () => void;
}) {
  return (
    <div className="set-range">
      <input
        id={id}
        type="range"
        data-testid={id}
        min={min}
        max={max}
        step={step}
        value={value}
        disabled={disabled}
        aria-valuetext={valueText}
        aria-describedby={describedBy}
        onChange={(e) => onChange(Number(e.target.value))}
        onPointerUp={onCommit}
        onKeyUp={onCommit}
        onBlur={onCommit}
      />
      <output htmlFor={id}>{text}</output>
    </div>
  );
}

/** Exclusive choices that each need a sentence, one below the other. */
export function SettingsChoices<T extends string>({
  name,
  labelledBy,
  value,
  choices,
  disabled = false,
  onChange,
}: {
  name: string;
  /** The id of the label of the row. */
  labelledBy: string;
  value: T | null;
  choices: ReadonlyArray<{ value: T; label: string; note?: string }>;
  disabled?: boolean;
  onChange: (value: T) => void;
}) {
  return (
    <div className="set-choices" role="radiogroup" aria-labelledby={labelledBy}>
      {choices.map((choice) => (
        <label key={choice.value}>
          <input
            type="radio"
            name={name}
            value={choice.value}
            checked={value === choice.value}
            disabled={disabled}
            onChange={() => onChange(choice.value)}
          />
          <span>
            {choice.label}
            {choice.note && <span className="set-row__note">{choice.note}</span>}
          </span>
        </label>
      ))}
    </div>
  );
}
