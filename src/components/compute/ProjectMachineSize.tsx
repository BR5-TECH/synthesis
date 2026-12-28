/**
 * The VM size of a project, in place of the size of its provider (RXU-FR-BACP,
 * RXU-FR-TXHM, RXU-FR-ZLNN). A size is used only after the author confirms its
 * price, so a choice on screen can differ from the one that runs use.
 */
import { useCallback, useEffect, useRef, useState } from "react";

import * as api from "../../api";
import { logInfo, logWarn } from "../../logging";
import type {
  ComputeProvider,
  DiskRules,
  MachineSize,
  ProjectSize,
  SizeQuote,
} from "../../types/compute";
import {
  computeErrorCode,
  computeErrorMessage,
  EXTRA_COST,
  formatHourly,
  limitsText,
  testedSettings,
} from "./computeText";
import { sameSize, sizeText } from "./sizeModel";
import { SizePicker } from "./SizePicker";
import { useComputeChanged } from "./useComputeData";
import { useServerTypes } from "./useServerTypes";

const sizeOf = ({ serverType, disk }: ComputeProvider): MachineSize => ({ serverType, disk });

export function ProjectMachineSize({ provider }: { provider: ComputeProvider }) {
  const { id } = provider;
  /** The size of the project. `undefined` before it is read. */
  const [stored, setStored] = useState<ProjectSize | null | undefined>(undefined);
  /** The size on screen. `null` is the size of the provider. */
  const [draft, setDraft] = useState<MachineSize | null>(null);
  const [rules, setRules] = useState<DiskRules | null>(null);
  const [quoted, setQuoted] = useState<{ key: string; quote: SizeQuote } | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const ownChoice = useRef<HTMLInputElement>(null);
  const priceText = useRef<HTMLParagraphElement>(null);
  /** The last read or save. The answer of an earlier read is not used. */
  const latest = useRef(0);

  const refused = useCallback((action: string, reason: unknown) => {
    logWarn(["frontend", "remote"], "machine size action refused", {
      action,
      code: computeErrorCode(reason),
    });
    setError(computeErrorMessage(reason));
  }, []);

  useEffect(() => {
    const turn = ++latest.current;
    Promise.all([api.loadMachineSize(id), api.listComputeKinds()])
      .then(([size, kinds]) => {
        if (turn !== latest.current) return;
        setStored(size);
        setDraft(size && (size.size ?? sizeOf(provider)));
        setRules(kinds.find(({ kind }) => kind === provider.kind)?.diskRules ?? null);
      })
      .catch((reason) => {
        if (turn === latest.current) refused("load", reason);
      });
    return () => {
      latest.current += 1;
    };
    // A change of the provider must not replace the size on screen.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [id, refused]);
  // A change of the provider can end the confirmation of the price.
  useComputeChanged(() => {
    // The first read, or a save, gives a newer answer.
    if (stored === undefined || busy) return;
    const turn = ++latest.current;
    api
      .loadMachineSize(id)
      .then((size) => {
        if (turn === latest.current) setStored(size);
      })
      .catch((reason) => refused("load", reason));
  });

  const list = useServerTypes({
    kind: provider.kind,
    providerId: id,
    location: provider.location,
    aws: provider.aws,
    listKey: draft && !provider.loginRequired ? testedSettings(provider) : "",
  });

  // The button goes away with the answer. The focus goes to the price and not to
  // the next button, so that a held Enter key confirms nothing.
  useEffect(() => {
    if (quoted) priceText.current?.focus();
  }, [quoted]);

  if (stored === undefined) {
    return error ? (
      <p className="docker-alert" role="alert">
        {error}
      </p>
    ) : null;
  }

  // RXU-FR-TXHM: a price of another size, or of earlier settings, is not shown.
  const key = `${draft && sizeText(draft)} ${testedSettings(provider)}`;
  const quote = quoted?.key === key ? quoted.quote : null;

  const save = async (size: MachineSize | null, price: SizeQuote | null) => {
    setError(null);
    setBusy(true);
    latest.current += 1;
    try {
      const saved = await api.saveMachineSize(id, size, price);
      setStored(saved);
      setDraft(saved?.size ?? null);
      setQuoted(null);
      if (saved) ownChoice.current?.focus();
      logInfo(["frontend", "remote"], "machine size of the project chosen", {
        ownSize: Boolean(saved),
      });
    } catch (reason) {
      // The project still has the stored size.
      if (!size) setDraft(stored?.size ?? sizeOf(provider));
      refused("save", reason);
    } finally {
      setBusy(false);
    }
  };

  const check = async () => {
    if (!draft || busy) return;
    setError(null);
    setBusy(true);
    try {
      setQuoted({ key, quote: await api.quoteMachineSize(id, draft) });
    } catch (reason) {
      refused("quote", reason);
    } finally {
      setBusy(false);
    }
  };

  const used = stored ? stored.size && sizeText(stored.size) : sizeText(sizeOf(provider));
  const isUsed = Boolean(draft && stored?.size && sameSize(draft, stored.size));
  // RXU-FR-ZLNN.
  const blocked = !stored
    ? null
    : !stored.size
      ? "The stored VM size of this project cannot be read, so no new VM starts. Choose a size, check its price, and confirm it."
      : !stored.confirmed
        ? "The provider changed after you confirmed the price of this size, so no new VM starts. Check the price and confirm it again."
        : null;

  return (
    <fieldset className="agent-env compute-size">
      <legend className="agent-env__legend">VM size of {provider.label}</legend>
      <div className="agent-env__choices" role="radiogroup" aria-label={`VM size of ${provider.label} for this project`}>
        <label className="agent-env__choice" data-selected={!draft}>
          <input
            type="radio"
            name={`machine-size-${id}`}
            checked={!draft}
            onChange={() => {
              setDraft(null);
              if (stored) void save(null, null);
            }}
          />
          <span className="agent-env__choice-text">
            <span className="agent-env__choice-label">Use the size of the provider</span>
            <span className="agent-env__choice-note">{sizeText(sizeOf(provider))}</span>
          </span>
        </label>
        <label className="agent-env__choice" data-selected={Boolean(draft)}>
          <input
            ref={ownChoice}
            type="radio"
            name={`machine-size-${id}`}
            checked={Boolean(draft)}
            onChange={() => setDraft(stored?.size ?? sizeOf(provider))}
          />
          <span className="agent-env__choice-text">
            <span className="agent-env__choice-label">Use another size for this project</span>
            <span className="agent-env__choice-note">
              With the same credentials and limits. A VM that exists keeps its size.
            </span>
          </span>
        </label>
      </div>
      {blocked && (
        <p className="docker-alert" role="alert">
          {blocked}
        </p>
      )}
      {draft && (
        <>
          <SizePicker
            size={draft}
            onChange={setDraft}
            location={provider.location}
            list={list}
            rules={rules}
            noList={
              provider.loginRequired
                ? "The sign-in of the provider ended, so there is no list. Sign in again in Global settings, in the Compute section."
                : undefined
            }
          />
          <div role="status">
            {!blocked && used && (
              <p className="t-ui-xs">
                {isUsed && stored?.price
                  ? `New VMs of this project have this size, at ${formatHourly(stored.price.hourly, stored.price.currency)}.`
                  : `This size is not used yet. New VMs of this project have: ${used}.`}
              </p>
            )}
          </div>
          {quote && (
            <p className="t-ui-xs compute-size-price" ref={priceText} tabIndex={-1}>
              One VM costs {formatHourly(quote.price.hourly, quote.price.currency)}
              {quote.architecture ? `, and has the architecture ${quote.architecture}` : ""}.
              {quote.extraCost && ` ${EXTRA_COST}`} {limitsText(provider)}
            </p>
          )}
          <div className="docker-actions compute-size-actions">
            {quote ? (
              <button
                key="confirm"
                type="button"
                className="btn btn--primary btn--sm"
                aria-disabled={busy}
                onClick={() => {
                  if (!busy) void save(draft, quote);
                }}
              >
                Confirm and use this size
              </button>
            ) : (
              (!isUsed || blocked) && (
                <button
                  key="check"
                  type="button"
                  className="btn btn--default btn--sm"
                  aria-disabled={busy || !draft.serverType.trim()}
                  onClick={() => {
                    if (draft.serverType.trim()) void check();
                  }}
                >
                  {busy ? "Checking the price…" : "Check the price"}
                </button>
              )
            )}
          </div>
        </>
      )}
      {error && (
        <p className="docker-alert" role="alert">
          {error}
        </p>
      )}
    </fieldset>
  );
}
