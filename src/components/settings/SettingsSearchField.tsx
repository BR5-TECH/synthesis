import { useEffect, useId, useRef } from "react";

import { onSettingsFind } from "../../events";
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
  onChange,
  onSubmit,
}: {
  value: string;
  onChange: (value: string) => void;
  /** SES-FR-KHMW: Enter in the field. */
  onSubmit: () => void;
}) {
  const id = useId();
  const field = useRef<HTMLInputElement>(null);
  const mac = isMacPlatform();

  useEffect(() => {
    const focus = () => {
      // SES-FR-AJEA: a dialog keeps the focus while it is open.
      if (document.querySelector("[aria-modal='true']")) return;
      field.current?.focus();
      field.current?.select();
    };
    const onKeyDown = (event: KeyboardEvent) => {
      const command = mac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
      if (!command || event.shiftKey || event.altKey || event.key.toLowerCase() !== "f") return;
      event.preventDefault();
      focus();
    };
    window.addEventListener("keydown", onKeyDown);
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    // The accelerator of the menu can take the key before this window does.
    void onSettingsFind(focus).then((fn) => {
      if (cancelled) fn();
      else unlisten = fn;
    });
    return () => {
      cancelled = true;
      window.removeEventListener("keydown", onKeyDown);
      unlisten?.();
    };
  }, [mac]);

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
