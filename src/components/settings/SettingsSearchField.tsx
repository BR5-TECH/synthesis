import { useCallback, useEffect, useId, useRef } from "react";

import { isImeComposing } from "../../imeComposition";
import { isMacPlatform } from "../../platform";
import { Icon } from "../icons";

/**
 * The search field of the Settings window
 * (`../../../specifications/ui/SES-settings-search.md` SES-FR-MVSX, SES-FR-AJEA,
 * SES-FR-KHMW, SES-FR-JVUT).
 */
export function SettingsSearchField({
  value,
  findRequest = 0,
  onChange,
  onSubmit,
}: {
  value: string;
  /** SES-FR-AJEA: counts the times the application menu relayed Find. */
  findRequest?: number;
  onChange: (value: string) => void;
  /** SES-FR-KHMW: Enter in the field. */
  onSubmit: () => void;
}) {
  const id = useId();
  const field = useRef<HTMLInputElement>(null);
  const mac = isMacPlatform();

  const focusField = useCallback(() => {
    // SES-FR-AJEA: a dialog keeps the focus while it is open.
    if (document.querySelector("[aria-modal='true']")) return;
    field.current?.focus();
    field.current?.select();
  }, []);

  useEffect(() => {
    if (findRequest > 0) focusField();
  }, [findRequest, focusField]);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      const command = mac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
      if (!command || event.shiftKey || event.altKey || event.key.toLowerCase() !== "f") return;
      event.preventDefault();
      focusField();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [mac, focusField]);

  return (
    <div className="set-search" role="search">
      <label className="sr-only" htmlFor={id}>
        Search settings
      </label>
      <Icon.Search size={14} className="icon set-search__icon" aria-hidden="true" />
      <input
        ref={field}
        id={id}
        className="input"
        type="text"
        placeholder="Search settings"
        autoComplete="off"
        spellCheck={false}
        value={value}
        onChange={(event) => onChange(event.target.value)}
        onKeyDown={(event) => {
          if (isImeComposing(event)) return;
          if (event.key === "Enter") {
            // The focus moves to the setting now, and this key must not press it.
            event.preventDefault();
            onSubmit();
          }
          if (event.key === "Escape" && value !== "") {
            event.preventDefault();
            onChange("");
          }
        }}
      />
      {value === "" ? (
        <kbd className="set-search__hint" aria-hidden="true">
          {mac ? "⌘F" : "Ctrl+F"}
        </kbd>
      ) : (
        <button
          type="button"
          className="set-search__clear"
          aria-label="Clear search"
          onClick={() => {
            onChange("");
            field.current?.focus();
          }}
        >
          <Icon.X size={12} aria-hidden="true" />
        </button>
      )}
    </div>
  );
}
