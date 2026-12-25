/**
 * The server types that a vendor offers. The list needs a credential: a stored
 * one, a completed sign-in, or a token that the author just entered.
 */
import { useEffect, useRef, useState } from "react";

import * as api from "../../api";
import { logDebug } from "../../logging";
import type {
  AwsSettings,
  ComputeProviderInput,
  ProviderKind,
  ServerType,
} from "../../types/compute";
import { computeErrorCode, computeErrorMessage } from "./computeText";

export interface ServerTypesQuery {
  kind: ProviderKind;
  /** The provider whose stored credential reads the list. */
  providerId: string | null;
  location: string;
  aws?: AwsSettings;
  signInId?: string;
  /** A token that is not stored yet. */
  secret?: string;
  /**
   * What the list depends on. A change reads it again. Empty where no
   * credential is there yet, or a value is not complete.
   */
  listKey: string;
}

/** A token that the author types is read when the typing rests. */
export const TOKEN_DELAY_MS = 500;

const AWS_REGION = /^[a-z]{2}(-[a-z]+)+-\d$/;

/** The `listKey` of the values of a form. `isStored`: the provider has a credential. */
export function typesKey(
  { kind, location, aws, signInId }: ComputeProviderInput,
  secret: string,
  isStored: boolean,
): string {
  // One list of Hetzner holds each location.
  if (kind === "hetzner") return secret || (isStored ? "stored" : "");
  if (kind !== "aws") return "";
  const region = location.trim();
  return (isStored || signInId) && AWS_REGION.test(region) && aws?.accountId && aws.roleName
    ? [signInId, region, aws.accountId, aws.roleName].join(" ")
    : "";
}

export interface ServerTypeList {
  types: ServerType[];
  reading: boolean;
  /** Why there is no list. */
  refusal: Refusal | null;
  again: () => void;
}

export interface Refusal {
  code: string;
  message: string;
}

export const refusalOf = (reason: unknown): Refusal => ({
  code: computeErrorCode(reason),
  message: computeErrorMessage(reason),
});

const NO_LIST = { types: [] as ServerType[], refusal: null as Refusal | null };

export function useServerTypes(query: ServerTypesQuery): ServerTypeList {
  const { kind, providerId, listKey } = query;
  /** The last answer, and what it is for. */
  const [answer, setAnswer] = useState({ ...NO_LIST, listKey: "" });
  const [reading, setReading] = useState(false);
  /** The last read. The answer of an earlier one is not shown. */
  const latest = useRef(0);

  const read = async () => {
    const turn = ++latest.current;
    setReading(true);
    let types: ServerType[] = [];
    let refusal: Refusal | null = null;
    try {
      const { location, aws, signInId, secret } = query;
      types = await api.listComputeServerTypes(kind, providerId, secret || null, {
        location: location.trim(),
        aws,
        signInId,
      });
    } catch (reason) {
      refusal = refusalOf(reason);
      logDebug(["frontend", "remote"], "server types not read", { code: refusal.code });
    }
    if (turn !== latest.current) return;
    setAnswer({ types, refusal, listKey });
    setReading(false);
  };

  useEffect(() => {
    if (listKey) void read();
    return () => {
      latest.current += 1;
      setAnswer({ ...NO_LIST, listKey: "" });
      setReading(false);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [kind, providerId, listKey]);

  // One render comes before the read of new values. It must not show the
  // answer for the values before them.
  const { types, refusal } = answer.listKey === listKey ? answer : NO_LIST;
  return { types, refusal: reading ? null : refusal, reading, again: () => void read() };
}
