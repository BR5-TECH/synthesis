/**
 * The server types that a vendor offers. The list needs a credential: a stored
 * one, a completed sign-in, or a token that the author just entered.
 */
import { useEffect, useRef, useState } from "react";

import * as api from "../../api";
import { logDebug } from "../../logging";
import type { AwsSettings, ProviderKind, ServerType } from "../../types/compute";
import { computeErrorCode } from "./computeText";

export interface ServerTypesQuery {
  kind: ProviderKind;
  /** The provider whose stored credential reads the list. */
  providerId: string | null;
  location: string;
  aws?: AwsSettings;
  signInId?: string;
  /**
   * What the list depends on. A change reads it again. Empty where no
   * credential is there yet, or a value is not complete.
   */
  listKey: string;
}

export interface ServerTypeList {
  types: ServerType[];
  reading: boolean;
  failed: boolean;
  /** Read the list with a token that is not stored. */
  readWith: (secret: string) => void;
}

export function useServerTypes(query: ServerTypesQuery): ServerTypeList {
  const { kind, providerId, listKey } = query;
  const [state, setState] = useState({
    types: [] as ServerType[],
    reading: false,
    failed: false,
  });
  /** The last read. The answer of an earlier one is not shown. */
  const latest = useRef(0);

  const read = async (secret: string | null) => {
    const turn = ++latest.current;
    setState((prev) => ({ ...prev, reading: true, failed: false }));
    let types: ServerType[] = [];
    let failed = false;
    try {
      const { location, aws, signInId } = query;
      types = await api.listComputeServerTypes(kind, providerId, secret, {
        location: location.trim(),
        aws,
        signInId,
      });
    } catch (reason) {
      failed = true;
      logDebug(["frontend", "remote"], "server types not read", {
        code: computeErrorCode(reason),
      });
    }
    if (turn === latest.current) setState({ types, reading: false, failed });
  };

  useEffect(() => {
    if (listKey) void read(null);
    return () => {
      latest.current += 1;
      setState({ types: [], reading: false, failed: false });
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [kind, providerId, listKey]);

  return { ...state, readWith: (secret) => void read(secret) };
}
