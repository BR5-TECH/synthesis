/**
 * The price of a provider that is not saved
 * (`../../../specifications/ui/RXU-remote-execution-ui.md` RXU-FR-IBMG,
 * RXU-FR-OJCY). Only the price of the values on screen is given back.
 */
import { useEffect, useRef, useState } from "react";

import * as api from "../../api";
import { logDebug } from "../../logging";
import type { ComputeProviderInput, SizeQuote } from "../../types/compute";
import { refusalOf, type Refusal } from "./useServerTypes";

/** A change of a field is read when the typing rests. */
export const QUOTE_DELAY_MS = 400;

/** The values that a price is for. The label is not one of them. */
const keyOf = (input: ComputeProviderInput): string => JSON.stringify({ ...input, label: "" });

export interface QuoteState {
  quote: SizeQuote | null;
  refusal: Refusal | null;
  /** Read the price again, for example after an act at the vendor. */
  again: () => void;
}

/** `input` is `null` while it is not complete. */
export function useQuote(input: ComputeProviderInput | null): QuoteState {
  const key = input && keyOf(input);
  const [answer, setAnswer] = useState<{
    key: string | null;
    quote: SizeQuote | null;
    refusal: Refusal | null;
  }>({ key: null, quote: null, refusal: null });
  const [tries, setTries] = useState(0);
  const latest = useRef(input);
  latest.current = input;
  const hasAsked = useRef(false);

  useEffect(() => {
    if (key === null) return;
    let live = true;
    const read = async () => {
      const asked = latest.current;
      if (!asked) return;
      try {
        const quote = await api.quoteComputeProvider(asked);
        if (live) setAnswer({ key, quote, refusal: null });
      } catch (reason) {
        const refusal = refusalOf(reason);
        logDebug(["frontend", "remote"], "price not read", { code: refusal.code });
        if (live) setAnswer({ key, quote: null, refusal });
      }
    };
    // The first price is wanted at once.
    const timer = setTimeout(() => void read(), hasAsked.current ? QUOTE_DELAY_MS : 0);
    hasAsked.current = true;
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [key, tries]);

  const isCurrent = key !== null && answer.key === key;
  return {
    quote: isCurrent ? answer.quote : null,
    refusal: isCurrent ? answer.refusal : null,
    again: () => {
      setAnswer({ key: null, quote: null, refusal: null });
      setTries((count) => count + 1);
    },
  };
}
