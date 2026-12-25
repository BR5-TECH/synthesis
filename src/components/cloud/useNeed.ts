/**
 * The need of the author and the machines that meet it (MPU-FR-PPCD …
 * MPU-FR-LUIU). The backend holds the price lists, so a change of the need asks
 * no provider again.
 */
import { useCallback, useEffect, useRef, useState } from "react";

import * as api from "../../api";
import { logWarn } from "../../logging";
import { useCloudHosts } from "../../state/cloudHosts";
import type { FirstHostNeed, HostNeed, HostOffer, ProviderOffers } from "../../types";
import { computeErrorCode, computeErrorMessage } from "../compute/computeText";

export interface ChosenOffer {
  providerId: string;
  label: string;
  offer: HostOffer;
}

interface NeedOptions {
  /** The project whose last need comes first. */
  project: string | null;
  /** A cloud host that changes its size, with the need that it has now. */
  host?: { id: string; need: HostNeed };
}

export function useNeed({ project, host }: NeedOptions) {
  const [need, setNeed] = useState<HostNeed | null>(host?.need ?? null);
  const [source, setSource] = useState<FirstHostNeed["source"] | null>(null);
  const [answers, setAnswers] = useState<readonly ProviderOffers[] | null>(null);
  const [reading, setReading] = useState(false);
  const [error, setError] = useState("");
  /** The provider that the author selected. */
  const [selected, select] = useState<string | null>(null);
  /** A machine that is not the cheapest match, for each provider. */
  const [picked, setPicked] = useState<Readonly<Record<string, HostOffer>>>({});
  const hosts = useCloudHosts();
  const turn = useRef(0);
  const hostId = host?.id ?? null;

  const read = useCallback(
    async (wanted: HostNeed) => {
      const mine = ++turn.current;
      setReading(true);
      try {
        const found = (await api.findHostOffers(wanted, hostId)) ?? [];
        if (mine !== turn.current) return;
        setAnswers(found);
        setError("");
      } catch (reason) {
        logWarn(["frontend", "remote"], "the offers were not read", {
          code: computeErrorCode(reason),
        });
        if (mine !== turn.current) return;
        // The machines of an earlier need are no answer to this one.
        setAnswers(null);
        setError(computeErrorMessage(reason));
      }
      setReading(false);
    },
    [hostId],
  );

  useEffect(() => {
    if (need) void read(need);
  }, [need, read]);
  useEffect(
    () => () => {
      turn.current += 1;
    },
    [],
  );

  const suggest = useCallback(async (from: string | null) => {
    try {
      const first = await api.suggestHostNeed(from);
      // The sizes of the laptop leave the place and the processor as they are.
      setNeed((now) =>
        now && from === null ? { ...first.need, area: now.area, architecture: now.architecture, cpu: now.cpu } : first.need,
      );
      setSource(first.source);
      setPicked({});
    } catch (reason) {
      logWarn(["frontend", "remote"], "the first need was not read", {
        code: computeErrorCode(reason),
      });
      setError(computeErrorMessage(reason));
    }
  }, []);

  useEffect(() => {
    if (!hostId) void suggest(project);
  }, [hostId, project, suggest]);

  const change = (next: Partial<HostNeed>) => {
    setSource(null);
    setPicked({});
    setNeed((now) => now && { ...now, ...next });
  };

  const offerOf = (one: ProviderOffers): HostOffer | null =>
    picked[one.providerId] ?? one.offers[0] ?? null;
  // MPU-FR-IRNU.
  const last = [...hosts].reverse().find((one) => !one.unrecorded)?.providerId;
  const at = (id: string | null | undefined) => answers?.find((one) => one.providerId === id);
  const lastOne = at(last);
  const current =
    at(selected) ??
    (lastOne && offerOf(lastOne) ? lastOne : answers?.find((one) => offerOf(one))) ??
    null;
  const offer = current && offerOf(current);
  const chosen: ChosenOffer | null =
    current && offer ? { providerId: current.providerId, label: current.label, offer } : null;

  return {
    need,
    source,
    change,
    likeThisComputer: () => void suggest(null),
    /** `null` until the providers answered for the first time. */
    answers,
    reading,
    error,
    again: () => need && void read(need),
    selected: current?.providerId ?? null,
    select,
    offerOf,
    /** Use a machine that is not the cheapest match. */
    pick: (providerId: string, one: HostOffer) => {
      select(providerId);
      setPicked((prev) => ({ ...prev, [providerId]: one }));
    },
    chosen,
  };
}

export type NeedState = ReturnType<typeof useNeed>;
