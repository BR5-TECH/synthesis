/**
 * The kinds of provider that are not set up yet, each with its sign-in beside it
 * (`../../../specifications/ui/MPU-move-project-ui.md` MPU-FR-VIIO).
 */
import { useCallback, useEffect, useRef, useState } from "react";

import * as api from "../../api";
import { logInfo, logWarn } from "../../logging";
import type { ComputeProvider, ComputeProviderInput, KindFacts } from "../../types/compute";
import { AwsLogin } from "../compute/AwsLogin";
import { computeErrorCode, computeErrorMessage, KIND_LABELS } from "../compute/computeText";
import { freeLabel, initialInput, SelectField, type Patch } from "../compute/formFields";
import { TokenLogin } from "../compute/TokenLogin";
import { signInKey, useAwsEntries } from "../compute/useAwsEntries";

const LOGIN_TEXT: Record<KindFacts["login"], [text: string, button: string]> = {
  token: ["Needs an API token to read and write", "Enter a token…"],
  browser: ["Sign in with the browser", "Sign in…"],
};

/** The kinds that make VMs, and the providers of this laptop. */
export function useProviderKinds() {
  const [kinds, setKinds] = useState<readonly KindFacts[] | null>(null);
  const [providers, setProviders] = useState<readonly ComputeProvider[]>([]);
  const [error, setError] = useState("");
  const read = useCallback(async () => {
    try {
      const [facts, saved] = await Promise.all([api.listComputeKinds(), api.listComputeProviders()]);
      setKinds(facts ?? []);
      setProviders((saved ?? []).filter((one) => one.provisions));
      setError("");
    } catch (reason) {
      logWarn(["frontend", "remote"], "the kinds of provider were not read", {
        code: computeErrorCode(reason),
      });
      setError(computeErrorMessage(reason));
    }
  }, []);
  useEffect(() => void read(), [read]);
  const missing = (kinds ?? []).filter(
    ({ kind }) => !providers.some((provider) => provider.kind === kind),
  );
  return { kinds, providers, missing, error, read };
}

interface ProviderRowsProps {
  kinds: readonly KindFacts[];
  providers: readonly ComputeProvider[];
  onAdded: () => void;
}

export function ProviderRows({ kinds, providers, onAdded }: ProviderRowsProps) {
  // With no provider at all, the token is the only thing to enter, so its field is there.
  const [open, setOpen] = useState<string | null>(
    () => (providers.length === 0 && kinds.find((one) => one.login === "token")?.kind) || null,
  );
  return (
    <div className="offers">
      <span className="offers__title">Add a provider to see its machines and prices</span>
      <div className="offers__list">
        {kinds.map((facts) => {
          const name = KIND_LABELS[facts.kind];
          const [text, button] = LOGIN_TEXT[facts.login];
          const isOpen = open === facts.kind;
          return (
            <div key={facts.kind}>
              <div className="offer offer--none">
                <span className="offer__name">{name}</span>
                <span className="offer__what offer__more">{text}</span>
                <button
                  type="button"
                  className="btn btn--default btn--sm"
                  aria-expanded={isOpen}
                  aria-label={isOpen ? `Close ${name}` : `${button.replace("…", "")}: ${name}`}
                  onClick={() => setOpen(isOpen ? null : facts.kind)}
                >
                  {isOpen ? "Close" : button}
                </button>
              </div>
              {isOpen && <Login facts={facts} providers={providers} onAdded={onAdded} />}
            </div>
          );
        })}
      </div>
    </div>
  );
}

interface LoginProps {
  facts: KindFacts;
  providers: readonly ComputeProvider[];
  onAdded: () => void;
}

function Login({ facts, providers, onAdded }: LoginProps) {
  const [input, setInput] = useState<ComputeProviderInput>(() => ({
    ...initialInput(facts.kind, undefined, facts),
    label: freeLabel(facts, providers),
  }));
  const patch: Patch = useCallback(
    (change) =>
      setInput((prev) => ({ ...prev, ...(typeof change === "function" ? change(prev) : change) })),
    [],
  );
  const known = useAwsEntries(facts.kind, providers, patch);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  // The account and the role come below the sign-in.
  const button = useRef<HTMLButtonElement>(null);
  const { signInId } = input;
  useEffect(() => {
    if (signInId) button.current?.scrollIntoView?.({ block: "nearest" });
  }, [signInId]);
  const isReady =
    facts.login === "token"
      ? Boolean(input.secret?.trim())
      : Boolean(input.signInId && input.aws?.accountId && input.aws.roleName);

  // The price of the VMs for runs is not confirmed here, so the provider makes
  // only the VM that the author creates in this dialog (CLH-FR-YNAF).
  const save = async () => {
    if (busy || !isReady) return;
    setBusy(true);
    setError("");
    try {
      await api.saveComputeProvider({ ...input, secret: input.secret?.trim() || undefined });
      logInfo(["frontend", "remote"], "compute provider added", { kind: facts.kind });
      onAdded();
    } catch (reason) {
      logWarn(["frontend", "remote"], "compute provider not added", {
        code: computeErrorCode(reason),
      });
      setError(computeErrorMessage(reason));
      setBusy(false);
    }
  };

  return (
    <form
      className="provider-row__login"
      onSubmit={(event) => {
        event.preventDefault();
        void save();
      }}
    >
      {facts.login === "token" ? (
        <TokenLogin input={input} patch={patch} />
      ) : (
        <>
          {known.entries.length > 1 && (
            <SelectField
              label="From ~/.aws/config"
              value={known.entry}
              options={known.entries.map((one) => [signInKey(one), one.name] as const)}
              onChange={known.choose}
            />
          )}
          {known.isFilled && (
            <AwsLogin
              key={known.entry}
              input={input}
              patch={patch}
              takesFocus={!known.chose}
            />
          )}
        </>
      )}
      {error && (
        <p className="env-note env-note--error" role="alert">
          {error}
        </p>
      )}
      <button
        ref={button}
        type="submit"
        className="btn btn--default btn--sm"
        aria-disabled={!isReady || busy}
      >
        Show machines
      </button>
    </form>
  );
}
