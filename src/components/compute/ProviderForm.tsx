/**
 * The edit form of one compute provider (RXU-FR-FORM, RXU-FR-BNKL, RXU-FR-SECR,
 * RXU-FR-KOFD). `AddMachine` adds a new one.
 */
import { useCallback, useState, type FormEvent } from "react";

import { useDebounced } from "../../hooks/useDebounced";
import type {
  ComputeProvider,
  ComputeProviderInput,
  KindFacts,
  ProviderKind,
} from "../../types/compute";
import { AwsLogin } from "./AwsLogin";
import { initialInput, NumberField, TextField, type Patch } from "./formFields";
import { SshFields } from "./SshFields";
import { TOKEN_DELAY_MS, typesKey, useServerTypes } from "./useServerTypes";
import { VmOptions } from "./VmOptions";

interface ProviderFormProps {
  provider: ComputeProvider;
  /** Absent for a kind that makes no machines. */
  facts?: KindFacts;
  busy: boolean;
  error: string | null;
  /** The SSH hosts that a connection can go through. */
  jumpHosts?: readonly ComputeProvider[];
  onSubmit: (input: ComputeProviderInput) => void;
  onCancel: () => void;
}

const TITLES: Record<ProviderKind, string> = {
  ssh: "SSH host",
  hetzner: "Hetzner provider",
  aws: "AWS provider",
};

export function ProviderForm({
  provider,
  facts,
  busy,
  error,
  jumpHosts = [],
  onSubmit,
  onCancel,
}: ProviderFormProps) {
  const { kind } = provider;
  const [input, setInput] = useState(() => initialInput(kind, provider, facts));
  const patch: Patch = useCallback(
    (change) =>
      setInput((prev) => ({ ...prev, ...(typeof change === "function" ? change(prev) : change) })),
    [],
  );
  const secret = useDebounced((input.secret ?? "").trim(), TOKEN_DELAY_MS);
  const list = useServerTypes({
    kind,
    providerId: provider.id,
    secret,
    location: input.location,
    aws: input.aws,
    signInId: input.signInId,
    listKey: typesKey(input, secret, true),
  });
  const isAwsReady = kind !== "aws" || Boolean(input.aws?.accountId && input.aws.roleName);

  const submit = (event: FormEvent) => {
    event.preventDefault();
    onSubmit({
      ...input,
      secret: input.secret?.trim() ? input.secret : undefined,
      passphrase: input.passphrase || undefined,
    });
  };

  return (
    <form className="compute-form" aria-label={`Edit ${TITLES[kind]}`} onSubmit={submit}>
      <TextField label="Label" first value={input.label} onChange={(label) => patch({ label })} />
      {kind === "ssh" && (
        <SshFields input={input} patch={patch} provider={provider} jumpHosts={jumpHosts} />
      )}
      {kind === "hetzner" && (
        <TextField
          label="API token"
          secret
          value={input.secret ?? ""}
          placeholder={`Stored: ${provider.maskedHint}. Leave empty to keep it.`}
          onChange={(next) => patch({ secret: next })}
        />
      )}
      {kind === "aws" && <AwsLogin input={input} patch={patch} provider={provider} />}
      {facts ? (
        <VmOptions input={input} patch={patch} list={list} rules={facts.diskRules} />
      ) : (
        // RXU-FR-FORM: a host that the author has costs nothing here and does not end.
        <div className="compute-form__row">
          <NumberField
            label="Runs at one time (optional)"
            value={input.maxRuns ?? 0}
            max={99}
            placeholder="No limit"
            onChange={(maxRuns) => patch({ maxRuns: maxRuns || null })}
          />
        </div>
      )}
      {error && (
        <p className="docker-alert" role="alert">
          {error}
        </p>
      )}
      <div className="docker-actions">
        <button
          type="submit"
          className="btn btn--primary"
          disabled={busy || !input.label.trim() || !isAwsReady}
        >
          Save
        </button>
        <button type="button" className="btn btn--ghost" onClick={onCancel}>
          Cancel
        </button>
      </div>
    </form>
  );
}
