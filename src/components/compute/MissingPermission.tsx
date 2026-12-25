/**
 * The role of a sign-in lacks a permission: the full policy that it needs
 * (`../../../specifications/ui/RXU-remote-execution-ui.md` RXU-FR-NAPV).
 */
import { useEffect, useState } from "react";

import * as api from "../../api";
import type { ProviderKind } from "../../types/compute";
import { CopyableText } from "../hosts/CopyableText";

export const policyOf = (permissions: readonly string[]): string =>
  JSON.stringify(
    {
      Version: "2012-10-17",
      Statement: [{ Effect: "Allow", Action: permissions, Resource: "*" }],
    },
    null,
    2,
  );

interface MissingPermissionProps {
  kind: ProviderKind;
  /** The sentence of the backend, which names the permission. The surface can have it. */
  message?: string;
  busy: boolean;
  onCheck: () => void;
}

export function MissingPermission({ kind, message, busy, onCheck }: MissingPermissionProps) {
  const [permissions, setPermissions] = useState<readonly string[]>([]);
  useEffect(() => {
    let live = true;
    void api
      .listComputeKinds()
      .then((kinds) => {
        if (live) setPermissions(kinds.find((one) => one.kind === kind)?.permissions ?? []);
      })
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [kind]);
  return (
    <div className="compute-confirm">
      {message && (
        <p className="env-note env-note--error" role="alert">
          {message}
        </p>
      )}
      {permissions.length > 0 && (
        <>
          <p className="env-note">
            This policy holds each permission that the role needs. Give it to your administrator, or
            add it to the permission set of the role:
          </p>
          <CopyableText text={policyOf(permissions)} />
        </>
      )}
      <button
        type="button"
        className="btn btn--default btn--sm"
        aria-disabled={busy}
        onClick={() => !busy && onCheck()}
      >
        {busy ? "Checking…" : "Check again"}
      </button>
    </div>
  );
}
