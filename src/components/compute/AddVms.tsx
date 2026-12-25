/**
 * Add a vendor of virtual machines
 * (`../../../specifications/ui/RXU-remote-execution-ui.md` RXU-FR-YEKR,
 * RXU-FR-IBMG, RXU-FR-OJCY, RXU-FR-SGQE, RXU-FR-NAPV): the login, and then one
 * card whose button is the save and the confirmation of the price.
 */
import { useCallback, useEffect, useRef, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";

import * as api from "../../api";
import { useDebounced } from "../../hooks/useDebounced";
import { logInfo, logWarn } from "../../logging";
import type {
  AwsSignInEntry,
  ComputeProvider,
  ComputeProviderInput,
  KindFacts,
  ServerType,
} from "../../types/compute";
import { AwsLogin } from "./AwsLogin";
import {
  computeErrorCode,
  durationText,
  EXTRA_COST,
  formatHourly,
  KIND_LABELS,
} from "./computeText";
import { initialInput, SelectField, TextField, type Patch } from "./formFields";
import { MissingPermission } from "./MissingPermission";
import { placeName } from "./places";
import { diskText, typeAt } from "./sizeModel";
import { useQuote } from "./useQuote";
import {
  refusalOf,
  TOKEN_DELAY_MS,
  typesKey,
  useServerTypes,
  type Refusal,
} from "./useServerTypes";
import { VmOptions } from "./VmOptions";

const HETZNER_CONSOLE = "https://console.hetzner.cloud/projects";

interface AddVmsProps {
  facts: KindFacts;
  providers: readonly ComputeProvider[];
  /** A rejection shows here, and the provider stays saved. */
  onAdded: (provider: ComputeProvider) => Promise<void>;
  onCancel: () => void;
}

/** The name of the vendor, and a number where another provider has it. */
function freeLabel(facts: KindFacts, providers: readonly ComputeProvider[]): string {
  const name = KIND_LABELS[facts.kind];
  const used = new Set(providers.map((one) => one.label));
  for (let count = 1; ; count += 1) {
    const label = count === 1 ? name : `${name} ${count}`;
    if (!used.has(label)) return label;
  }
}

const signInKey = (entry: AwsSignInEntry) => JSON.stringify(entry);

/** RXU-FR-YEKR: the values of the last AWS provider, where the laptop has none. */
function lastSignIn(providers: readonly ComputeProvider[]): AwsSignInEntry | null {
  const last = [...providers].reverse().find((one) => one.aws);
  if (!last?.aws) return null;
  const { startUrl, ssoRegion, accountId, roleName } = last.aws;
  return { name: last.label, startUrl, ssoRegion, accountId, roleName, region: last.location };
}

export function AddVms({ facts, providers, onAdded, onCancel }: AddVmsProps) {
  const { kind } = facts;
  const vendor = KIND_LABELS[kind];
  const [input, setInput] = useState<ComputeProviderInput>(() => ({
    ...initialInput(kind, undefined, facts),
    label: freeLabel(facts, providers),
  }));
  const patch: Patch = useCallback(
    (change) =>
      setInput((prev) => ({ ...prev, ...(typeof change === "function" ? change(prev) : change) })),
    [],
  );
  const [entries, setEntries] = useState<readonly AwsSignInEntry[]>([]);
  const [entry, setEntry] = useState("");
  const [saved, setSaved] = useState<ComputeProvider | null>(null);
  const [busy, setBusy] = useState(false);
  const [refusal, setRefusal] = useState<Refusal | null>(null);

  const fill = useCallback(
    (next: AwsSignInEntry) => {
      setEntry(signInKey(next));
      patch((prev) => ({
        signInId: undefined,
        location: next.region || prev.location,
        aws: prev.aws && {
          ...prev.aws,
          startUrl: next.startUrl,
          ssoRegion: next.ssoRegion || prev.aws.ssoRegion,
          accountId: next.accountId,
          accountName: "",
          roleName: next.roleName,
        },
      }));
    },
    [patch],
  );

  // AWP-FR-ZFIO: the values only fill the form.
  useEffect(() => {
    if (kind !== "aws") return;
    let live = true;
    void api
      .listAwsSignIns()
      .catch((reason: unknown) => {
        logWarn(["frontend", "remote"], "aws configuration not read", {
          code: computeErrorCode(reason),
        });
        return [];
      })
      .then((found) => {
        if (!live) return;
        const known = (found ?? []).filter((one) => one.startUrl);
        setEntries(known);
        const first = known[0] ?? lastSignIn(providers);
        if (first) fill(first);
      });
    return () => {
      live = false;
    };
    // The providers of the start fill the form one time.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [kind, fill]);

  const typed = (input.secret ?? "").trim();
  const secret = useDebounced(typed, TOKEN_DELAY_MS);
  const listKey = typed === secret ? typesKey(input, secret, false) : "";
  const list = useServerTypes({
    kind,
    providerId: null,
    secret,
    location: input.location,
    aws: input.aws,
    signInId: input.signInId,
    listKey,
  });
  const location = input.location.trim();
  const serverType = typeAt(list.types, input.serverType, location);
  const isRead = list.types.length > 0;
  const wanted: ComputeProviderInput | null = isRead
    ? { ...input, serverType, location, secret: typed || undefined }
    : null;
  const { quote, refusal: noPrice, again } = useQuote(wanted);
  // The card stays while the values under it change, so that no field goes away.
  const login = kind === "hetzner" ? typed : typesKey({ ...input, location: facts.location }, "", false);
  const [accepted, setAccepted] = useState("");
  useEffect(() => {
    if (isRead) setAccepted(login);
  }, [isRead, login]);
  const hasCard = login !== "" && accepted === login;

  const step = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (hasCard) step.current?.scrollIntoView?.({ block: "nearest" });
  }, [hasCard]);

  const finish = async (provider: ComputeProvider) => {
    try {
      await onAdded(provider);
    } catch (reason) {
      setRefusal(refusalOf(reason));
    }
  };
  const use = async () => {
    if (busy || !wanted || !quote) return;
    setBusy(true);
    setRefusal(null);
    try {
      const provider = await api.saveComputeProvider(
        { ...wanted, label: input.label.trim() || vendor },
        quote,
      );
      logInfo(["frontend", "remote"], "compute provider added", { kind });
      setSaved(provider);
      await finish(provider);
    } catch (reason) {
      const why = refusalOf(reason);
      logWarn(["frontend", "remote"], "compute provider not added", { code: why.code });
      setRefusal(why);
      // CPV-FR-BWTE: the price changed since it was read.
      if (why.code === "spend_not_confirmed") again();
    } finally {
      setBusy(false);
    }
  };

  const cancel = (
    <button type="button" className="btn btn--ghost" onClick={onCancel}>
      Cancel
    </button>
  );
  if (saved) {
    return (
      <div className="add-machine__step">
        <p className="env-note">{saved.label} is saved.</p>
        {refusal && (
          <p className="docker-alert" role="alert">
            {refusal.message}
          </p>
        )}
        <div className="docker-actions">
          {cancel}
          <button
            type="button"
            className="btn btn--primary"
            onClick={() => {
              setRefusal(null);
              void finish(saved);
            }}
          >
            Try again
          </button>
        </div>
      </div>
    );
  }

  const why = list.refusal ?? noPrice ?? refusal;
  const price = quote && formatHourly(quote.price.hourly, quote.price.currency);
  return (
    <div ref={step} className="add-machine__step">
      {kind === "hetzner" ? (
        <HetznerLogin input={input} patch={patch} />
      ) : (
        <>
          {entries.length > 1 && (
            <SelectField
              label="From ~/.aws/config"
              value={entry}
              options={entries.map((one) => [signInKey(one), one.name] as const)}
              onChange={(key) => {
                const next = entries.find((one) => signInKey(one) === key);
                if (next) fill(next);
              }}
            />
          )}
          <AwsLogin key={entry} input={input} patch={patch} primary />
        </>
      )}
      {(list.reading || typed !== secret) && (
        <p className="env-note" role="status">
          Reading the server types and their prices…
        </p>
      )}
      {why?.code === "permission_missing" ? (
        <MissingPermission
          kind={kind}
          message={why.message}
          busy={list.reading}
          onCheck={list.refusal ? list.again : again}
        />
      ) : (
        why && (
          <div className="compute-confirm" role="alert">
            <p className="docker-alert">{why.message}</p>
            {why !== refusal && why.code !== "token_rejected" && (
              <button
                type="button"
                className="btn btn--default btn--sm"
                onClick={list.refusal ? list.again : again}
              >
                Try again
              </button>
            )}
          </div>
        )
      )}
      {hasCard && (
        <section className="add-machine__card" aria-label={`Virtual machines of ${vendor}`}>
          <VmFacts input={{ ...input, serverType, location }} type={list.types.find((one) => one.name === serverType)} />
          {serverType !== input.serverType && (
            <p className="env-note">
              {placeName(location)} does not offer {input.serverType}, so this uses {serverType}.
            </p>
          )}
          <p className="add-machine__price" role="status">
            {price
              ? `${price} for each VM, at most ${countText(input.maxMachines)}`
              : (list.refusal ?? noPrice)
                ? "There is no price for these values."
                : "Reading the price…"}
          </p>
          {quote?.extraCost && <p className="env-note">{EXTRA_COST}</p>}
          <p className="env-note">{endsText(input)}</p>
          <details className="set-more">
            <summary>Options</summary>
            <div className="set-more__text compute-form__fields">
              <TextField
                label="Label"
                value={input.label}
                onChange={(label) => patch({ label })}
              />
              <VmOptions
                input={{ ...input, serverType }}
                patch={patch}
                list={list}
                rules={facts.diskRules}
              />
            </div>
          </details>
        </section>
      )}
      <div className="docker-actions">
        {cancel}
        {hasCard && (
          <button
            type="button"
            className="btn btn--primary"
            aria-disabled={!quote || busy}
            onClick={() => void use()}
          >
            {price ? `Use ${vendor} at ${price}` : `Use ${vendor}`}
          </button>
        )}
      </div>
    </div>
  );
}

const countText = (count: number) => (count === 1 ? "1 VM" : `${count} VMs`);

const ENDS = {
  merged: "Ends when the pull request is merged, ",
  work_done: "Ends when the work of the run is done, ",
  limits_only: "Ends ",
};

const endsText = (input: ComputeProviderInput) =>
  `${ENDS[input.destroyWhen]}after ${durationText(input.idleTimeoutMinutes)} with no turn, and after ${durationText(input.maxLifetimeMinutes)} at most.`;

function VmFacts({ input, type }: { input: ComputeProviderInput; type?: ServerType }) {
  return (
    <p className="add-machine__facts">
      {[
        input.serverType,
        type && `${type.cores} processors`,
        type && `${type.memoryGb} GB`,
        diskText(input.disk),
        placeName(input.location),
      ]
        .filter(Boolean)
        .join(" · ")}
    </p>
  );
}

function HetznerLogin({ input, patch }: { input: ComputeProviderInput; patch: Patch }) {
  const [failed, setFailed] = useState(false);
  const open = () => {
    setFailed(false);
    void Promise.resolve()
      .then(() => openUrl(HETZNER_CONSOLE))
      .catch(() => {
        logWarn(["frontend", "remote"], "the hetzner console could not be opened", {});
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
