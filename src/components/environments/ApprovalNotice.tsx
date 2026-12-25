/**
 * A host of the tailnet waits for an approval in the browser
 * (`../../../specifications/core/CPV-compute-providers.md` CPV-FR-CLDC).
 */
import { useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";

import { logWarn } from "../../logging";

/** The site of an `https` address, and nothing for any other text. */
function siteOf(address: string): string | null {
  try {
    const url = new URL(address);
    return url.protocol === "https:" ? url.host : null;
  } catch {
    return null;
  }
}

interface ApprovalNoticeProps {
  /** The host that asks, as the author calls it. */
  name: string;
  /** It comes from the host, so it opens only on an act of the author. */
  address: string;
}

export function ApprovalNotice({ name, address }: ApprovalNoticeProps) {
  const [failed, setFailed] = useState(false);
  const site = siteOf(address);
  if (!site) return null;

  const open = () => {
    setFailed(false);
    void Promise.resolve()
      .then(() => openUrl(address))
      .catch(() => {
        // The address signs the author in, so no record holds it.
        logWarn(["frontend", "remote"], "the approval page could not be opened", {});
        setFailed(true);
      });
  };

  return (
    <span className="env-approval">
      <span className="env-approval__text">
        {failed
          ? `The browser did not open. Open this address yourself: ${address}`
          : `${name} asks you to approve this connection on ${site}. It continues by itself after that.`}
      </span>
      <button type="button" className="btn btn--primary btn--sm" onClick={open}>
        Open in browser
      </button>
    </span>
  );
}
