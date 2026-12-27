import type { ReactNode } from "react";
import type { AgenticIntegration } from "../types";
import { AgenticField } from "./AgenticAuthTabs";

/**
 * The credential row of an agentic tab whose token has no shape of its own:
 * Codex's access token (AII-FR-XXSQ) and Mistral Vibe's API key (AII-FR-BZYD). It is a
 * password field with Verify on it. It never holds the stored value, and it says
 * what an empty field does.
 */
export function TokenRow({
  id,
  label,
  testId,
  noun,
  integration,
  value,
  validation,
  source,
  onChange,
  verifyButton,
}: {
  id: string;
  label: string;
  testId: string;
  /** What the texts call the credential: "token" or "key". */
  noun: string;
  integration: AgenticIntegration;
  value: string;
  /** The inline complaint about `value`, or `""`. */
  validation: string;
  /** Where the author gets the credential. */
  source: ReactNode;
  onChange: (value: string) => void;
  verifyButton: ReactNode;
}) {
  const stored = integration.keyState === "set";
  const noteId = `${id}-note`;
  const placeholder = !stored
    ? "required"
    : integration.maskedHint
      ? `•••• ${integration.maskedHint}`
      : `a ${noun} is stored`;
  return (
    <AgenticField
      id={id}
      label={label}
      noteId={noteId}
      noteTestId={`${testId}-note`}
      warn={validation !== ""}
      note={
        validation || (
          <>
            {stored ? `Leave empty to re-verify with the stored ${noun}.` : "Required."} {source}
          </>
        )
      }
      marginBottom={10}
    >
      <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
        <input
          id={id}
          type="password"
          className="input input--mono"
          data-testid={testId}
          spellCheck={false}
          autoComplete="off"
          aria-invalid={validation !== "" || undefined}
          aria-describedby={noteId}
          placeholder={placeholder}
          value={value}
          onChange={(e) => onChange(e.target.value)}
          style={{ flex: 1 }}
        />
        {verifyButton}
      </div>
    </AgenticField>
  );
}
