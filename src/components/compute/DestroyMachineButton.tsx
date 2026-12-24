/**
 * The destroy button of a VM (RXU-FR-HSBT, RXU-FR-WXGU). The first press says
 * what is lost, and the second one destroys.
 */
import { useEffect, useId, useRef, useState } from "react";

interface DestroyMachineButtonProps {
  /** The name of the VM, for the accessible name. */
  name: string;
  /** What the destroy loses. */
  loss: string;
  label?: string;
  onDestroy: () => Promise<void>;
}

export function DestroyMachineButton({
  name,
  loss,
  label = "Destroy",
  onDestroy,
}: DestroyMachineButtonProps) {
  const [step, setStep] = useState<"rest" | "armed" | "busy">("rest");
  const id = useId();
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  const press = async () => {
    if (step === "busy") return;
    if (step === "rest") {
      setStep("armed");
      return;
    }
    setStep("busy");
    try {
      await onDestroy();
    } finally {
      // The VM usually goes with its row.
      if (mounted.current) setStep("rest");
    }
  };

  const text = { rest: label, armed: "Confirm destroy", busy: "Destroying…" }[step];
  return (
    <span className="compute-destroy">
      <span className="compute-destroy__loss" id={id} role="status">
        {step === "armed" ? loss : ""}
      </span>
      <button
        type="button"
        className="btn btn--danger btn--sm"
        aria-label={step === "busy" ? `Destroying ${name}` : `${step === "armed" ? "Confirm destroy" : "Destroy"} ${name}`}
        aria-describedby={step === "armed" ? id : undefined}
        // Not `disabled`, so the button keeps the focus during the destroy.
        aria-disabled={step === "busy"}
        onBlur={() => setStep((now) => (now === "armed" ? "rest" : now))}
        onClick={(event) => {
          // WebKit does not focus a clicked button, and the loss of the focus
          // is what takes the first press back.
          event.currentTarget.focus();
          void press();
        }}
      >
        {text}
      </button>
    </span>
  );
}
