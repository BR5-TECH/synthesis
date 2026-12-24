/**
 * The form of one compute provider (RXU-FR-FORM, RXU-FR-BNKL, RXU-FR-SECR,
 * RXU-FR-KOFD).
 */
import { useCallback, useState, type FormEvent } from "react";

import type {
  ComputeProvider,
  ComputeProviderInput,
  DestroyWhen,
  KindFacts,
  ProviderKind,
} from "../../types/compute";
import { AwsFields } from "./AwsFields";
import { DESTROY_WHEN } from "./computeText";
import {
  initialInput,
  NumberField,
  SelectField,
  TextField,
  type KindFieldsProps,
  type Patch,
} from "./formFields";
import { HetznerFields } from "./HetznerFields";
import { SizePicker } from "./SizePicker";
import { SshFields } from "./SshFields";
import { useServerTypes } from "./useServerTypes";

interface ProviderFormProps {
  kind: ProviderKind;
  /** The record that is edited. Absent for a new one. */
  provider?: ComputeProvider;
  /** Absent for a kind that makes no machines. */
  facts?: KindFacts;
  busy: boolean;
  error: string | null;
  /** The SSH hosts that a connection can go through. */
  jumpHosts?: readonly ComputeProvider[];
  onSubmit: (input: ComputeProviderInput) => void;
  onCancel: () => void;
}

const FIELDS: Record<ProviderKind, (props: KindFieldsProps) => React.ReactNode> = {
  ssh: SshFields,
  hetzner: HetznerFields,
  aws: AwsFields,
};
const TITLES: Record<ProviderKind, [name: string, label: string]> = {
  ssh: ["SSH host", "Build server"],
  hetzner: ["Hetzner provider", "Hetzner"],
  aws: ["AWS provider", "AWS"],
};

const AWS_REGION = /^[a-z]{2}(-[a-z]+)+-\d$/;

/**
 * What the list of the server types depends on, for each vendor: empty where
 * the form has nothing yet that can read it.
 */
const LIST_KEYS: Record<ProviderKind, (input: ComputeProviderInput, saved: boolean) => string> = {
  ssh: () => "",
  // One list holds each location. An entered token is read on a button.
  hetzner: (_, saved) => (saved ? "stored" : ""),
  aws: ({ location, aws, signInId }, saved) =>
    (saved || signInId) && AWS_REGION.test(location.trim()) && aws?.accountId && aws.roleName
      ? [signInId, location.trim(), aws.accountId, aws.roleName].join(" ")
      : "",
};

export function ProviderForm({
  kind,
  provider,
  facts,
  busy,
  error,
  jumpHosts = [],
  onSubmit,
  onCancel,
}: ProviderFormProps) {
  const [input, setInput] = useState(() => initialInput(kind, provider, facts));
  const patch: Patch = useCallback(
    (change) =>
      setInput((prev) => ({ ...prev, ...(typeof change === "function" ? change(prev) : change) })),
    [],
  );
  const Fields = FIELDS[kind];
  const [name, example] = TITLES[kind];
  // RXU-FR-EWSH: a new AWS provider needs a sign-in, and each one a role.
  const ready =
    kind !== "aws" ||
    (Boolean(input.signInId || provider) && Boolean(input.aws?.accountId && input.aws.roleName));

  const secret = (input.secret ?? "").trim();
  const list = useServerTypes({
    kind,
    providerId: provider?.id ?? null,
    location: input.location,
    aws: input.aws,
    signInId: input.signInId,
    listKey: LIST_KEYS[kind](input, Boolean(provider)),
  });

  const submit = (event: FormEvent) => {
    event.preventDefault();
    onSubmit({
      ...input,
      secret: input.secret?.trim() ? input.secret : undefined,
      passphrase: input.passphrase || undefined,
    });
  };

  return (
    <form
      className="compute-form"
      aria-label={`${provider ? "Edit" : "Add"} ${name}`}
      onSubmit={submit}
    >
      <TextField
        label="Label"
        first
        value={input.label}
        placeholder={example}
        onChange={(label) => patch({ label })}
      />
      <Fields input={input} patch={patch} provider={provider} jumpHosts={jumpHosts} />
      {facts && (kind !== "aws" || input.signInId || provider) && (
        <>
          {secret && (
            <button
              type="button"
              className="btn btn--default btn--sm compute-form__list"
              aria-disabled={list.reading}
              onClick={() => {
                if (!list.reading) list.readWith(secret);
              }}
            >
              List the server types
            </button>
          )}
          <SizePicker
            size={{ serverType: input.serverType, disk: input.disk }}
            onChange={({ serverType, disk }) => patch({ serverType, disk })}
            location={input.location}
            list={list}
            rules={facts.diskRules}
          />
        </>
      )}
      {kind === "ssh" ? (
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
      ) : (
        <>
            <SelectField
              label="Destroy the VM"
              value={input.destroyWhen}
              options={DESTROY_WHEN}
              note="The idle timeout and the maximum lifetime apply with each choice. A VM that has no turn ends after the idle timeout, also while a pull request waits."
              onChange={(destroyWhen) => patch({ destroyWhen: destroyWhen as DestroyWhen })}
            />
          <div className="compute-form__row">
            <NumberField
              label="Idle timeout (minutes)"
              value={input.idleTimeoutMinutes}
              max={1440}
              onChange={(idleTimeoutMinutes) => patch({ idleTimeoutMinutes })}
            />
            <NumberField
              label="Maximum lifetime (minutes)"
              value={input.maxLifetimeMinutes}
              max={1440}
              onChange={(maxLifetimeMinutes) => patch({ maxLifetimeMinutes })}
            />
            <NumberField
              label="Maximum VMs"
              value={input.maxMachines}
              max={20}
              onChange={(maxMachines) => patch({ maxMachines })}
            />
          </div>
        </>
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
          disabled={busy || !input.label.trim() || !ready}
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
