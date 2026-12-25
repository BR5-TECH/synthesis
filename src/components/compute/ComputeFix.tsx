/**
 * The button beside a failure of a provider, and what it asks
 * (`../../../specifications/ui/RXU-remote-execution-ui.md` RXU-FR-XJOD,
 * RXU-FR-FYIR). It stands on the row of an executor and in the run region.
 */
import { useCallback, useEffect, useRef, useState } from "react";

import * as api from "../../api";
import { isFocusLost } from "../../hooks/lostFocus";
import { logWarn } from "../../logging";
import { formatSectionAddress } from "../../settingsWindow";
import type { ComputeProvider, MachineSize, SizeQuote } from "../../types/compute";
import {
  computeErrorCode,
  computeErrorMessage,
  EXTRA_COST,
  formatHourly,
  limitsText,
} from "./computeText";
import { MissingPermission } from "./MissingPermission";
import { CheckedProvider, ProviderCheck } from "./ProviderCheck";
import { fixFor, type FixKind } from "./providerFix";
import { signInAgain } from "./signInAgain";
import { useAwsSignIn } from "./useAwsSignIn";
import { useProviderCheck } from "./useProviderCheck";

interface ComputeFixProps {
  providerId: string;
  label: string;
  /** The code of the failure. */
  code: string | null | undefined;
  /** The cause is gone. */
  onFixed: () => void;
}

/** The size of this project, whose price the author did not confirm. */
interface OwnSize {
  size: MachineSize;
  quote: SizeQuote;
}

export function ComputeFix({ providerId, label, code, onFixed }: ComputeFixProps) {
  const fix = fixFor(code);
  const [provider, setProvider] = useState<ComputeProvider | null>(null);
  const [asks, setAsks] = useState<{ kind: FixKind; own: OwnSize | null } | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const signIn = useAwsSignIn();
  const kind = fix?.kind;
  /** The author pressed the button, which goes away with its question. */
  const isPressed = useRef(false);

  const attempt = useCallback(async (what: string, work: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    try {
      await work();
    } catch (reason) {
      logWarn(["frontend", "remote"], "a failure of a provider was not corrected", {
        what,
        code: computeErrorCode(reason),
      });
      setError(computeErrorMessage(reason));
    } finally {
      setBusy(false);
    }
  }, []);

  const find = useCallback(async () => {
    const found = (await api.listComputeProviders()).find((one) => one.id === providerId);
    if (!found) throw new Error("provider_missing: This provider does not exist any more.");
    setProvider(found);
    return found;
  }, [providerId]);

  // A project can have a size of its own, and then its price is the open question.
  const readPrice = useCallback(async () => {
    await find();
    const stored = await api.loadMachineSize(providerId);
    const own =
      stored?.size && !stored.confirmed
        ? { size: stored.size, quote: await api.quoteMachineSize(providerId, stored.size) }
        : null;
    setAsks({ kind: "price", own });
  }, [find, providerId]);

  // To read a price is no decision, so the author confirms it with one press.
  useEffect(() => {
    if (kind === "price") void attempt("read_price", readPrice);
    else setAsks(null);
  }, [kind, attempt, readPrice]);

  if (!fix) return null;

  const start = () => {
    isPressed.current = true;
    return attempt(fix.kind, async () => {
      if (fix.kind === "edit") {
        await api.openSettingsWindow(formatSectionAddress("global", "compute", providerId));
        return;
      }
      if (fix.kind === "price") return readPrice();
      const found = await find();
      if (fix.kind === "sign_in") {
        if (await signInAgain(found, signIn.signIn)) onFixed();
        return;
      }
      setAsks({ kind: fix.kind, own: null });
    });
  };

  if (asks && provider) {
    const { own } = asks;
    return (
      <div className="compute-fix">
        {own ? (
          <div className="compute-confirm">
            <p className="t-ui-xs">
              One VM of this project costs{" "}
              {formatHourly(own.quote.price.hourly, own.quote.price.currency)}.
              {own.quote.extraCost && ` ${EXTRA_COST}`} {limitsText(provider)}
            </p>
            <button
              type="button"
              className="btn btn--primary btn--sm"
              aria-disabled={busy}
              onClick={() =>
                !busy &&
                void attempt("confirm_size", async () => {
                  await api.saveMachineSize(providerId, own.size, own.quote);
                  onFixed();
                })
              }
            >
              Use {label} at {formatHourly(own.quote.price.hourly, own.quote.price.currency)}
            </button>
          </div>
        ) : asks.kind === "policy" ? (
          <NeededPolicy provider={provider} onReady={onFixed} />
        ) : (
          <CheckedProvider
            provider={provider}
            onReady={onFixed}
            holdsFocus={isPressed.current}
          />
        )}
        {error && (
          <p className="docker-alert" role="alert">
            {error}
          </p>
        )}
      </div>
    );
  }

  return (
    <div className="compute-fix">
      <div className="env-actions">
        <button
          type="button"
          className="btn btn--default btn--sm"
          aria-label={`${fix.label}: ${label}`}
          // Not `disabled`, so the button keeps the focus while it works.
          aria-disabled={busy}
          onClick={() => !busy && void start()}
        >
          {fix.label}
        </button>
        {signIn.waiting && (
          <>
            <span className="t-ui-xs" role="status">
              Approve the sign-in in your browser.
            </span>
            <button type="button" className="btn btn--ghost btn--sm" onClick={signIn.cancel}>
              Cancel the sign-in
            </button>
          </>
        )}
      </div>
      {(error ?? signIn.error) && (
        <p className="docker-alert" role="alert">
          {error ?? signIn.error}
        </p>
      )}
    </div>
  );
}

/**
 * RXU-FR-NAPV: the policy, before any test. A connection test does not use each
 * permission, so only the author starts it.
 */
function NeededPolicy({
  provider,
  onReady,
}: {
  provider: ComputeProvider;
  onReady: () => void;
}) {
  const [current, setCurrent] = useState(provider);
  const check = useProviderCheck(current, {
    onChanged: (saved) => saved && setCurrent(saved),
    onReady,
  });
  const { refusal, result } = check;
  const isMissing = refusal?.code === "permission_missing";
  // The button that asked for the policy went away with it.
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (isFocusLost(box.current)) box.current?.focus();
  }, []);
  return (
    <div ref={box} className="compute-check" tabIndex={-1}>
      <MissingPermission
        kind={provider.kind}
        message={isMissing ? refusal.message : undefined}
        busy={check.doing !== null}
        onCheck={() => void check.checkAgain()}
      />
      {(result || (refusal && !isMissing)) && <ProviderCheck provider={current} check={check} />}
    </div>
  );
}
