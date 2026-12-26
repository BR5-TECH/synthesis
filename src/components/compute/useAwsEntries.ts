/**
 * The sign-in values that this laptop knows already, which fill the form of a
 * new AWS provider (`../../../specifications/ui/RXU-remote-execution-ui.md`
 * RXU-FR-YEKR, AWP-FR-ZFIO). Adding VMs for runs and a new cloud host use it.
 */
import { useCallback, useEffect, useState } from "react";

import * as api from "../../api";
import { logWarn } from "../../logging";
import type { AwsSignInEntry, ComputeProvider, ProviderKind } from "../../types/compute";
import { computeErrorCode } from "./computeText";
import type { Patch } from "./formFields";

export const signInKey = (entry: AwsSignInEntry) => JSON.stringify(entry);

/** RXU-FR-YEKR: the values of the last AWS provider, where the laptop has none. */
function lastSignIn(providers: readonly ComputeProvider[]): AwsSignInEntry | null {
  const last = [...providers].reverse().find((one) => one.aws);
  if (!last?.aws) return null;
  const { startUrl, ssoRegion, accountId, roleName } = last.aws;
  return { name: last.label, startUrl, ssoRegion, accountId, roleName, region: last.location };
}

export function useAwsEntries(
  kind: ProviderKind,
  providers: readonly ComputeProvider[],
  patch: Patch,
) {
  const [entries, setEntries] = useState<readonly AwsSignInEntry[]>([]);
  const [entry, setEntry] = useState("");
  /** The values of the laptop are read, so that no field changes under the author. */
  const [isFilled, setFilled] = useState(kind !== "aws");
  const [chose, setChose] = useState(false);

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
        setFilled(true);
      });
    return () => {
      live = false;
    };
    // The providers of the start fill the form one time.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [kind, fill]);

  return {
    entries,
    entry,
    isFilled,
    /** The author chose an entry, so the first field takes no focus. */
    chose,
    choose: (key: string) => {
      const next = entries.find((one) => signInKey(one) === key);
      setChose(true);
      if (next) fill(next);
    },
  };
}
