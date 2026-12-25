/**
 * One connection that a dialog makes, with its steps, its questions, and the copy
 * of the settings (`../../../specifications/ui/RNU-remote-environments-ui.md`
 * RNU-FR-STEP, RNU-FR-TEKF, RNU-FR-OZVA, RNU-FR-FRST). The dialog of the
 * environments and the move dialog use it.
 */
import { useEffect, useRef, useState } from "react";

import * as api from "../../api";
import { onEnvironmentChanged } from "../../environmentEvents";
import { logInfo, logWarn } from "../../logging";
import type {
  ComputeProvider,
  ConnectAnswer,
  ConnectInput,
  Environment,
  EnvironmentFailure,
  SettingsLeft,
  SshHostInput,
} from "../../types";
import { codeOf, sentenceOf, type ShownStep } from "./environmentText";
import { applyCopy, type CopyChoice } from "./FirstSetup";

/** What a second try adds to the first one. */
type More = Pick<ConnectInput, "confirmedKey" | "confirmedHost" | "updateNow" | "newHost">;
type Call = (more: More) => Promise<ConnectAnswer>;

const failed = (reason: unknown): EnvironmentFailure => ({
  code: "environment_failed",
  message: sentenceOf(reason),
  fatal: true,
});

/** RNU-FR-OZVA: the host answers, and it wants another user, key, or passphrase. */
const REFUSED_SIGN_INS = ["ssh_auth_failed", "ssh_key_locked"];

/** The host whose sign-in the author corrects. A jump host is not the target. */
interface RefusedSignIn {
  host: ComputeProvider;
  /** The connection that goes on after the correction. */
  goOn: Call;
}

/** The record of a saved SSH host, or `null` where it cannot be read. */
const hostOf = async (id: string | null | undefined): Promise<ComputeProvider | null> => {
  if (!id) return null;
  try {
    return (await api.listLaptopSshHosts()).find((host) => host.id === id) ?? null;
  } catch {
    return null;
  }
};

const refusedBy = async (
  failure: EnvironmentFailure,
  target: string | null,
  goOn: Call,
): Promise<RefusedSignIn | null> => {
  const host = await hostOf(failure.signInHost?.id ?? target);
  return host && { host, goOn };
};

/** `copies`: the author read what the connection copies, so it is not asked again. */
interface Making {
  name: string;
  call: Call;
  copies: boolean;
}

interface ConnectionProps {
  copy: CopyChoice;
  /** The connection stands, and it copied no settings. */
  onArrive: (environment: Environment) => void;
  /** The settings are copied. `left` is what did not go along. */
  onCopied: (id: string, left: readonly SettingsLeft[]) => void;
  /** The connection stands, and the copy of the settings did not work. */
  onCopyFailed: (id: string, error: string) => void;
}

export function useConnection({ copy, onArrive, onCopied, onCopyFailed }: ConnectionProps) {
  const [making, setMaking] = useState<Making | null>(null);
  const [step, setStep] = useState<ShownStep | null>(null);
  const [approval, setApproval] = useState<string | null>(null);
  const [failure, setFailure] = useState<EnvironmentFailure | null>(null);
  const [refused, setRefused] = useState<RefusedSignIn | null>(null);
  const [connecting, setConnecting] = useState<string | null>(null);
  const connectingRef = useRef(connecting);
  connectingRef.current = connecting;
  /** The answer of a try that the author left counts no more. */
  const attempt = useRef(0);
  const ends = useRef({ onArrive, onCopied, onCopyFailed });
  ends.current = { onArrive, onCopied, onCopyFailed };

  // A connection that waits for an update still tries, and its answer can come.
  const isTrying = making !== null && (!failure || failure.code === "service_update_waits");

  const cancel = () => {
    attempt.current += 1;
    void api.disconnectEnvironment(connecting).catch(() => {});
    setConnecting(null);
    setMaking(null);
  };

  // RNU-FR-STEP: a host that has no record yet tells its steps with no id.
  useEffect(() => {
    let stop: (() => void) | undefined;
    let gone = false;
    void onEnvironmentChanged((change) => {
      if (change.id === null) {
        setStep(change.step);
        setApproval(change.approval);
      } else if (!("removed" in change)) {
        // An environment that was connected before is `reconnecting`. A new host has
        // no id here, and it is `connecting`.
        const known = connectingRef.current;
        if (known ? change.id !== known : change.state !== "connecting") return;
        if (change.state !== "connecting" && change.state !== "reconnecting") return;
        setStep(change.step);
        setApproval(change.approval);
        // This try goes on while the older service works, so the author can wait.
        if (change.failure?.code === "service_update_waits") setFailure(change.failure);
      }
    })
      .then((fn) => {
        if (gone) fn();
        else stop = fn;
      })
      .catch(() => {});
    return () => {
      gone = true;
      stop?.();
    };
  }, []);

  /** RNU-FR-FRST, RNU-FR-MGNX: the copy is a step of the connection. */
  const copyTo = async (id: string, name: string) => {
    const mine = ++attempt.current;
    setFailure(null);
    setApproval(null);
    setConnecting(id);
    setStep("copy");
    setMaking({ name, call: known(id), copies: true });
    try {
      const left = await applyCopy(id, copy);
      if (mine !== attempt.current) return;
      setConnecting(null);
      setMaking(null);
      ends.current.onCopied(id, left);
    } catch (reason) {
      logWarn(["frontend"], "the settings were not copied", { code: codeOf(reason) });
      if (mine !== attempt.current) return;
      setConnecting(null);
      setMaking(null);
      ends.current.onCopyFailed(id, sentenceOf(reason));
    }
  };

  /** `corrects` is the sign-in that this try changes. */
  const run = async (
    name: string,
    call: Call,
    copies = false,
    more: More = {},
    corrects: RefusedSignIn | null = null,
  ) => {
    const mine = ++attempt.current;
    setStep(null);
    setApproval(null);
    setFailure(null);
    setMaking({ name, call, copies });
    let answer: ConnectAnswer;
    let isStored = true;
    try {
      answer = await call(more);
    } catch (reason) {
      isStored = false;
      answer = { environment: null, sshHost: null, failure: failed(reason) };
    }
    if (mine !== attempt.current) return;
    if (answer.failure || !answer.environment) {
      const why = answer.failure ?? failed("");
      logWarn(["frontend"], "an environment was not reached", { code: why.code });
      // The host is saved now, so the next try does not save it again.
      const again = answer.environment
        ? known(answer.environment.id)
        : answer.sshHost
          ? toHost({ sshHost: answer.sshHost })
          : call;
      const target = answer.sshHost ?? answer.environment?.sshHost ?? null;
      const next = REFUSED_SIGN_INS.includes(why.code)
        ? await refusedBy(why, target, again)
        : // A sign-in that could not be saved is still the one to correct.
          isStored
          ? null
          : corrects;
      if (mine !== attempt.current) return;
      setMaking({ name, call: again, copies });
      setRefused(next);
      setFailure(why);
      return;
    }
    logInfo(["frontend"], "an environment is connected", {});
    const { host } = answer.environment;
    if (copies && host && !host.hasSettings && !host.locked)
      void copyTo(answer.environment.id, answer.environment.name);
    else {
      setConnecting(null);
      setMaking(null);
      ends.current.onArrive(answer.environment);
    }
  };

  const toHost =
    (input: ConnectInput): Call =>
    (more) => {
      setConnecting(null);
      return api.connectEnvironment({ ...input, ...more });
    };
  /** RNU-FR-OZVA. The number of runs of the record is no part of the fields. */
  const corrected =
    ({ host, goOn }: RefusedSignIn, input: SshHostInput): Call =>
    (more) =>
      goOn({ ...more, newHost: { ...input, ...{ maxRuns: host.maxRuns } } });
  const known =
    (id: string): Call =>
    (more) => {
      setConnecting(id);
      return api.connectEnvironment({ environment: id, ...more });
    };

  return {
    /** What `ConnectSteps` shows, or `null` with no connection in progress. */
    making,
    step,
    approval,
    failure,
    isTrying,
    cancel,
    copyTo,
    toHost: (name: string, input: ConnectInput, copies: boolean) =>
      void run(name, toHost(input), copies),
    toEnvironment: (one: Pick<Environment, "id" | "name">) => void run(one.name, known(one.id)),
    pair: (code: string, address: string | null) =>
      void run("Pair", () => api.pairEnvironment(code, address)),
    /** The buttons of `ConnectSteps`. `leave` closes a failure. */
    steps: (leave: () => void) =>
      making && {
        name: making.name,
        step,
        approval,
        failure,
        refusedHost: refused?.host ?? null,
        onCancel: () => {
          cancel();
          leave();
        },
        onRetry: () => void run(making.name, making.call, making.copies),
        onConfirmKey: (confirmedKey: string, confirmedHost: string | undefined) =>
          void run(making.name, making.call, making.copies, { confirmedKey, confirmedHost }),
        onSignIn: (input: SshHostInput) => {
          if (refused) void run(making.name, corrected(refused, input), making.copies, {}, refused);
        },
        onUpdateNow: () => void run(making.name, making.call, making.copies, { updateNow: true }),
        onBack: () => {
          if (isTrying || connecting) cancel();
          else setMaking(null);
          leave();
        },
      },
  };
}
