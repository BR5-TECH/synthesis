/**
 * The connection test of one provider, and the acts that end what it found
 * (`../../../specifications/ui/RXU-remote-execution-ui.md` RXU-FR-TEST,
 * RXU-FR-VHTN, RXU-FR-XJOD). The row of a provider, the add flow, and the act
 * beside a failure use it.
 */
import { useEffect, useState } from "react";

import * as api from "../../api";
import { onComputeApprovalChanged } from "../../computeEvents";
import { logInfo, logWarn } from "../../logging";
import type { ComputeProvider, ComputeProviderTest, PriceQuote } from "../../types/compute";
import type { SshHostInput } from "../../types/environments";
import { testedSettings } from "./computeText";
import { initialInput } from "./formFields";
import { refusalOf, type Refusal } from "./useServerTypes";

export interface ProviderCheckOptions {
  /** The record changed. It is absent where another record changed. */
  onChanged: (saved?: ComputeProvider) => void;
  /** The provider can take runs. `corrected` where an act of the author did it. */
  onReady?: (provider: ComputeProvider, corrected: boolean) => void;
}

/** RXU-FR-VHTN: a host with a confirmed key and each tool, or a confirmed price. */
const isReady = (provider: ComputeProvider, result: ComputeProviderTest) =>
  provider.kind === "ssh"
    ? result.confirmed && result.missing.length === 0
    : Boolean(result.price && provider.confirmedPrice);

export function useProviderCheck(
  provider: ComputeProvider,
  { onChanged, onReady }: ProviderCheckOptions,
) {
  const [tested, setTested] = useState<{ settings: string; result: ComputeProviderTest } | null>(
    null,
  );
  const [doing, setDoing] = useState<"test" | "install" | null>(null);
  const [approval, setApproval] = useState<string | null>(null);
  const [refusal, setRefusal] = useState<Refusal | null>(null);
  const [corrected, setCorrected] = useState(false);
  // RXU-FR-SPND: a test of earlier settings gives no price to confirm.
  const result = tested?.settings === testedSettings(provider) ? tested.result : null;

  // CPV-FR-CLDC: the host of this test can ask the author.
  useEffect(() => {
    if (!doing) return;
    let stop: (() => void) | undefined;
    let gone = false;
    void onComputeApprovalChanged((change) => {
      if (change.providerId === provider.id) setApproval(change.address);
    })
      .then((fn) => {
        if (gone) fn();
        else stop = fn;
      })
      .catch(() => {});
    return () => {
      gone = true;
      stop?.();
      setApproval(null);
    };
  }, [doing, provider.id]);

  const refuse = (action: string, reason: unknown) => {
    const why = refusalOf(reason);
    logWarn(["frontend", "remote"], "compute provider action refused", { action, code: why.code });
    setRefusal(why);
  };

  const finish = (target: ComputeProvider, answer: ComputeProviderTest, isAct: boolean) => {
    setTested({ settings: testedSettings(target), result: answer });
    if (!isReady(target, answer)) return;
    if (isAct) setCorrected(true);
    onReady?.(target, isAct);
  };

  /** `isAct` where the author just corrected something. */
  const run = async (target = provider, isAct = false) => {
    if (doing) return;
    setDoing("test");
    setRefusal(null);
    setTested(null);
    if (!isAct) setCorrected(false);
    try {
      const answer = await api.testComputeProvider(target.id);
      logInfo(["frontend", "remote"], "compute provider tested", { kind: target.kind });
      finish(target, answer, isAct);
    } catch (reason) {
      refuse("test", reason);
    } finally {
      setDoing(null);
    }
  };

  /** CPV-FR-NYBS: the key can be the one of a jump host. */
  const confirmKey = async (fingerprint: string, host: string) => {
    setRefusal(null);
    try {
      const saved = await api.confirmComputeHostKey(host, fingerprint);
      onChanged(host === provider.id ? saved : undefined);
      await run(provider, true);
    } catch (reason) {
      refuse("confirm_host_key", reason);
    }
  };

  /** Another user, key, or passphrase for `host`, which can be a jump host. */
  const signIn = async (input: SshHostInput, host = provider) => {
    setRefusal(null);
    const isOwn = host.id === provider.id;
    try {
      const saved = await api.saveComputeProvider({ ...initialInput("ssh", host), ...input });
      onChanged(isOwn ? saved : undefined);
      await run(isOwn ? saved : provider, true);
    } catch (reason) {
      refuse("host_sign_in", reason);
    }
  };

  /** REX-FR-HWBP: `password` is for this one installation. */
  const install = async (password?: string) => {
    if (doing) return;
    setDoing("install");
    setRefusal(null);
    try {
      const answer = await api.installHostTools(provider.id, password);
      logInfo(["frontend", "remote"], "tools of a host installed", {
        missing: answer.missing.length,
      });
      finish(provider, answer, true);
    } catch (reason) {
      refuse("install_tools", reason);
    } finally {
      setDoing(null);
    }
  };

  const confirmSpend = async (price: PriceQuote) => {
    setRefusal(null);
    try {
      const saved = await api.confirmComputeSpend(provider.id, price);
      setCorrected(true);
      onChanged(saved);
      onReady?.(saved, true);
    } catch (reason) {
      refuse("confirm_spend", reason);
    }
  };

  return {
    result,
    doing,
    approval,
    refusal,
    corrected,
    run: () => run(),
    checkAgain: () => run(provider, true),
    confirmKey,
    signIn,
    install,
    confirmSpend,
  };
}

export type ProviderCheckState = ReturnType<typeof useProviderCheck>;
