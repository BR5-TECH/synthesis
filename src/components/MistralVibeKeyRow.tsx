import { useState, type ReactNode } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";

import { logWarn } from "../logging";
import type { AgenticIntegration } from "../types";
import { accessTokenValidation, type AgenticDraft } from "./agenticDraft";
import { TokenRow } from "./TokenRow";

/** The page of the Mistral account where the author makes the key. */
export const MISTRAL_KEY_PAGE = "https://chat.mistral.ai/code/extensions";

/** AII-FR-BZYD, AII-FR-MXZF: the API key row of the Mistral Vibe tab. */
export function MistralVibeKeyRow({
  integration,
  draft,
  onEdit,
  verifyButton,
}: {
  integration: AgenticIntegration;
  draft: AgenticDraft;
  onEdit: (patch: Partial<AgenticDraft>) => void;
  verifyButton: ReactNode;
}) {
  const [failed, setFailed] = useState(false);
  const open = () => {
    setFailed(false);
    void Promise.resolve()
      .then(() => openUrl(MISTRAL_KEY_PAGE))
      .catch(() => {
        logWarn(["frontend", "remote"], "the key page of Mistral could not be opened", {});
        setFailed(true);
      });
  };
  return (
    <TokenRow
      id={`agentic-api-key-${integration.vendor}`}
      label="API key"
      testId="agentic-api-key"
      noun="key"
      integration={integration}
      value={draft.apiKey}
      validation={accessTokenValidation(draft.apiKey, "API key")}
      source={
        <>
          Make a new key on the{" "}
          <a
            className="settings-note-link"
            href={MISTRAL_KEY_PAGE}
            onClick={(e) => {
              e.preventDefault();
              open();
            }}
            // A middle click must not load the page in the application window.
            onAuxClick={(e) => e.preventDefault()}
          >
            extensions page of your Mistral account
          </a>
          .{" "}
          <span role="status">
            {failed && `The page did not open. Go to ${MISTRAL_KEY_PAGE}.`}
          </span>
        </>
      }
      onChange={(apiKey) => onEdit({ apiKey })}
      verifyButton={verifyButton}
    />
  );
}
