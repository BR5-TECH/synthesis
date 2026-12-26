/**
 * The login of a provider that has an API token (RXU-FR-YEKR, MPU-FR-VIIO).
 */
import { useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";

import { logWarn } from "../../logging";
import type { ComputeProviderInput } from "../../types/compute";
import { TextField, type Patch } from "./formFields";

const HETZNER_CONSOLE = "https://console.hetzner.cloud/projects";

export function TokenLogin({ input, patch }: { input: ComputeProviderInput; patch: Patch }) {
  const [failed, setFailed] = useState(false);
  const open = () => {
    setFailed(false);
    void Promise.resolve()
      .then(() => openUrl(HETZNER_CONSOLE))
      .catch(() => {
        logWarn(["frontend", "remote"], "the console of a provider could not be opened", {});
        setFailed(true);
      });
  };
  return (
    <>
      <p className="env-note">
        In the Hetzner console, open a project, then <strong>Security</strong>,{" "}
        <strong>API tokens</strong>, and generate a token with <strong>Read &amp; Write</strong>.
        Paste it here.
      </p>
      <div className="add-machine__token">
        <TextField
          label="API token"
          secret
          first
          value={input.secret ?? ""}
          onChange={(secret) => patch({ secret })}
        />
        <button type="button" className="btn btn--default" onClick={open}>
          Open the Hetzner console
        </button>
      </div>
      {failed && (
        <p className="env-note" role="status">
          The browser did not open. Open this address yourself: {HETZNER_CONSOLE}
        </p>
      )}
    </>
  );
}
