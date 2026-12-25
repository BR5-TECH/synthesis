/**
 * The kinds of machine as buttons, so that one act starts the flow
 * (`../../../specifications/ui/RXU-remote-execution-ui.md` RXU-FR-ACQN,
 * RXU-FR-SECT, RXU-FR-RYVS).
 */
import { useEffect, useRef } from "react";

import type { ComputeProvider, ProviderKind } from "../../types/compute";
import { KIND_LABELS } from "./computeText";

/** Each kind with its name and its one sentence. */
export const KINDS: readonly [ProviderKind, string, string][] = [
  [
    "ssh",
    "A computer that you have",
    "Runs work on a host that you reach over SSH or Tailscale. It costs nothing more.",
  ],
  [
    "hetzner",
    "Hetzner",
    "Synthesis makes a cloud server for a run and destroys it after it. You pay by the hour, with your own token.",
  ],
  [
    "aws",
    "AWS",
    "Synthesis makes an EC2 instance for a run and terminates it after it. You sign in with IAM Identity Center.",
  ],
];

interface MachineKindsProps {
  labelId: string;
  /** The providers that the pool does not hold. */
  ready?: readonly ComputeProvider[];
  onReady?: (provider: ComputeProvider) => void;
  onKind: (kind: ProviderKind) => void;
  /** The kind whose flow just closed, so that the focus returns to its button. */
  returnTo: ProviderKind | null;
}

export function MachineKinds({ labelId, ready = [], onReady, onKind, returnTo }: MachineKindsProps) {
  const buttons = useRef(new Map<ProviderKind, HTMLButtonElement>());
  useEffect(() => {
    if (returnTo) buttons.current.get(returnTo)?.focus();
    // The buttons are not on screen while a flow is.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  // The button of an added provider goes away with it.
  const count = useRef(ready.length);
  useEffect(() => {
    if (ready.length < count.current && document.activeElement === document.body)
      buttons.current.get("ssh")?.focus();
    count.current = ready.length;
  }, [ready.length]);

  return (
    <div className="env-actions" role="group" aria-labelledby={labelId}>
      {ready.map((provider) => (
        <button
          key={provider.id}
          type="button"
          className="btn btn--default btn--sm"
          title={`${KIND_LABELS[provider.kind]}, set up before`}
          onClick={(event) => {
            // WebKit does not focus a clicked button.
            event.currentTarget.focus();
            onReady?.(provider);
          }}
        >
          {/* The verb says that it is one act. The label can be the name of a vendor. */}
          Add {provider.label}
        </button>
      ))}
      {KINDS.map(([kind, name, note]) => (
        <button
          key={kind}
          ref={(node) => {
            if (node) buttons.current.set(kind, node);
            else buttons.current.delete(kind);
          }}
          type="button"
          className="btn btn--default btn--sm"
          title={note}
          onClick={() => onKind(kind)}
        >
          {name}…
        </button>
      ))}
    </div>
  );
}
