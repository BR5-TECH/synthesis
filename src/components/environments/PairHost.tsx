/**
 * An environment that a pairing code reaches with no SSH
 * (`../../../specifications/ui/RNU-remote-environments-ui.md` RNU-FR-ADDS).
 */
import { useId, useState, type FormEvent } from "react";

interface PairHostProps {
  onPair: (code: string, address: string | null) => void;
  onBack: () => void;
}

export function PairHost({ onPair, onBack }: PairHostProps) {
  const [code, setCode] = useState("");
  const [address, setAddress] = useState("");
  const id = useId();
  const submit = (event: FormEvent) => {
    event.preventDefault();
    onPair(code, address.trim() || null);
  };
  return (
    <form className="env-dialog__form" onSubmit={submit}>
      <div className="modal__body env-dialog__scroll">
        <div className="docker-field">
          <label className="t-label" htmlFor={`${id}-code`}>
            Pairing code
          </label>
          <textarea
            id={`${id}-code`}
            className="textarea input--mono"
            rows={3}
            autoFocus
            spellCheck={false}
            value={code}
            aria-describedby={`${id}-code-note`}
            onChange={(e) => setCode(e.target.value)}
          />
          <p className="env-note" id={`${id}-code-note`}>
            Make one in the settings of the environment on a connected computer. Or unpack the
            service package on the host, and run <code>./synthesis-host pair 0.0.0.0:7421</code>{" "}
            there.
          </p>
        </div>
        <div className="docker-field">
          <label className="t-label" htmlFor={`${id}-address`}>
            Address of the host <span className="docker-field__optional">(optional)</span>
          </label>
          <input
            id={`${id}-address`}
            className="input input--mono"
            value={address}
            placeholder="box.example.com:7421"
            spellCheck={false}
            aria-describedby={`${id}-address-note`}
            onChange={(e) => setAddress(e.target.value)}
          />
          <p className="env-note" id={`${id}-address-note`}>
            The code names the addresses that the host knows. Enter another one for a VPN or a
            forwarded port.
          </p>
        </div>
      </div>
      <div className="modal__actions">
        <button type="button" className="btn btn--ghost btn--sm" onClick={onBack}>
          Back
        </button>
        <button type="submit" className="btn btn--primary btn--sm" disabled={!code.trim()}>
          Pair
        </button>
      </div>
    </form>
  );
}
