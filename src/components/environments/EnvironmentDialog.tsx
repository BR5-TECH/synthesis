/**
 * Connect to a remote environment and choose a project in it
 * (`../../../specifications/ui/RNU-remote-environments-ui.md` RNU-FR-ENTR …
 * RNU-FR-YSNW, RNU-FR-JQTP).
 */
import { useEffect, useRef, useState } from "react";

import * as api from "../../api";
import { onEnvironmentChanged } from "../../environmentEvents";
import { useModalFocus } from "../../hooks/useModalFocus";
import { logInfo, logWarn } from "../../logging";
import { windowEnvironment } from "../../state/environmentAddress";
import { useEnvironments, useEnvironmentsLoaded } from "../../state/environments";
import type {
  ComputeProvider,
  ConnectAnswer,
  ConnectInput,
  Environment,
  EnvironmentFailure,
  ProjectHandle,
  SettingsLeft,
  SshHostInput,
} from "../../types";
import { initialInput } from "../compute/formFields";
import { ChooseProject } from "./ChooseProject";
import { ConnectHost } from "./ConnectHost";
import { ConnectSteps } from "./ConnectSteps";
import {
  codeOf,
  sentenceOf,
  STATE_TEXT,
  TRANSPORT_TEXT,
  type ShownStep,
} from "./environmentText";
import { applyCopy, FirstSetup, useCopyChoice } from "./FirstSetup";
import { LockedSecrets } from "./LockedSecrets";
import { PairHost } from "./PairHost";

interface EnvironmentDialogProps {
  onOpen: (handle: ProjectHandle) => void;
  onClose: () => void;
  /**
   * RNU-FR-JQTP: what the dialog starts with: the host list, or the connection
   * to one environment. Absent for the saved environments.
   */
  start?: "hosts" | Environment;
}

/** `copies`: the author read what the connection copies, so it is not asked again. */
type View =
  | { kind: "list" }
  | { kind: "hosts" }
  | { kind: "pair" }
  | { kind: "connect"; name: string; call: Call; copies: boolean }
  | { kind: "setup"; id: string; error: string }
  | { kind: "project"; id: string; left: readonly SettingsLeft[] };

/** What a second try adds to the first one. */
type More = Pick<ConnectInput, "confirmedKey" | "confirmedHost" | "updateNow">;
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
  isTarget: boolean;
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
  const id = failure.signInHost?.id ?? target;
  const isTarget = id === target;
  // The save of a jump host goes to the computer of the window. In a window of an
  // environment that is not this laptop, and the record of the laptop is the one.
  if (!isTarget && windowEnvironment() !== null) return null;
  const host = await hostOf(id);
  return host && { host, isTarget, goOn };
};

export function EnvironmentDialog({ onOpen, onClose, start }: EnvironmentDialogProps) {
  const environments = useEnvironments();
  const loaded = useEnvironmentsLoaded();
  const [view, setView] = useState<View>({ kind: start === "hosts" ? "hosts" : "list" });
  const [step, setStep] = useState<ShownStep | null>(null);
  const [approval, setApproval] = useState<string | null>(null);
  const [failure, setFailure] = useState<EnvironmentFailure | null>(null);
  const [refused, setRefused] = useState<RefusedSignIn | null>(null);
  const copy = useCopyChoice();
  const [connecting, setConnecting] = useState<string | null>(null);
  const connectingRef = useRef(connecting);
  connectingRef.current = connecting;
  /** The answer of a try that the author left counts no more. */
  const attempt = useRef(0);
  const dialogRef = useRef<HTMLDivElement>(null);
  const cancelRef = useRef<() => void>(() => {});

  const cancel = () => {
    attempt.current += 1;
    void api.disconnectEnvironment(connecting).catch(() => {});
    setConnecting(null);
    setView({ kind: "list" });
  };
  cancelRef.current = cancel;
  const busy = view.kind === "connect" && !failure;
  useModalFocus(dialogRef, () => (busy ? cancelRef.current() : onClose()), { capture: true });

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

  const choose = (id: string, left: readonly SettingsLeft[] = []) =>
    setView({ kind: "project", id, left });

  const arrive = (environment: Environment) => {
    setConnecting(null);
    const isFresh = environment.host && !environment.host.hasSettings && !environment.host.locked;
    if (isFresh) setView({ kind: "setup", id: environment.id, error: "" });
    else choose(environment.id);
  };

  /** RNU-FR-FRST, RNU-FR-MGNX: the copy is a step of the connection. */
  const copyTo = async (id: string, name: string) => {
    const mine = ++attempt.current;
    setFailure(null);
    setApproval(null);
    setConnecting(id);
    setStep("copy");
    setView({ kind: "connect", name, call: known(id), copies: true });
    try {
      const left = await applyCopy(id, copy);
      if (mine !== attempt.current) return;
      setConnecting(null);
      choose(id, left);
    } catch (reason) {
      logWarn(["frontend"], "the settings were not copied", { code: codeOf(reason) });
      if (mine !== attempt.current) return;
      setConnecting(null);
      setView({ kind: "setup", id, error: sentenceOf(reason) });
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
    setView({ kind: "connect", name, call, copies });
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
      setView({ kind: "connect", name, call: again, copies });
      setRefused(next);
      setFailure(why);
      return;
    }
    logInfo(["frontend"], "an environment is connected", {});
    const { host } = answer.environment;
    if (copies && host && !host.hasSettings && !host.locked)
      void copyTo(answer.environment.id, answer.environment.name);
    else arrive(answer.environment);
  };

  const toHost =
    (input: ConnectInput): Call =>
    (more) => {
      setConnecting(null);
      return api.connectEnvironment({ ...input, ...more });
    };
  /** RNU-FR-OZVA. The number of runs of the record is no part of the fields. */
  const corrected = ({ host, isTarget, goOn }: RefusedSignIn, input: SshHostInput): Call =>
    isTarget
      ? toHost({ newHost: { ...input, ...{ maxRuns: host.maxRuns } } })
      : async (more) => {
          await api.saveComputeProvider({ ...initialInput("ssh", host), ...input });
          return goOn(more);
        };
  const known =
    (id: string): Call =>
    (more) => {
      setConnecting(id);
      return api.connectEnvironment({ environment: id, ...more });
    };

  const begun = useRef(false);
  useEffect(() => {
    if (begun.current || !start || start === "hosts") return;
    begun.current = true;
    if (start.state === "connected") arrive(start);
    else void run(start.name, known(start.id));
    // The dialog starts one time.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const current =
    view.kind === "setup" || view.kind === "project"
      ? (environments.find((one) => one.id === view.id) ?? null)
      : null;
  // With nothing to choose from, the first thing to do is to add one.
  const shown = view.kind === "list" && loaded && environments.length === 0 ? "hosts" : view.kind;
  const toList = environments.length > 0 ? () => setView({ kind: "list" }) : null;
  const connection = view.kind === "connect" ? view : null;

  const title = {
    list: "Remote environments",
    hosts: "Connect to a host",
    pair: "Connect with a pairing code",
    connect: connection?.name ?? "",
    setup: current?.name ?? "",
    project: current ? `Open a project on ${current.name}` : "",
  }[shown];

  return (
    <div className="scrim env-dialog__scrim">
      <div
        ref={dialogRef}
        className="modal env-dialog"
        role="dialog"
        aria-modal="true"
        aria-label={title}
        tabIndex={-1}
      >
        <div className="modal__head">
          <div className="modal__title">{title}</div>
          <button
            type="button"
            className="btn btn--ghost btn--sm"
            aria-label="Close"
            onClick={() => {
              if (busy) cancel();
              onClose();
            }}
          >
            ✕
          </button>
        </div>
        {shown === "list" && (
          <>
            <div className="modal__body env-dialog__scroll">
              <ul className="env-list">
                {environments.map((one) => (
                  <li key={one.id}>
                    <span className="env-list__what">
                      <span className="env-list__name">{one.name}</span>
                      <span className="env-list__state" data-state={one.state}>
                        {STATE_TEXT[one.state]}
                        {one.transport && ` over ${TRANSPORT_TEXT[one.transport]}`}
                      </span>
                    </span>
                    <button
                      type="button"
                      className="btn btn--default btn--sm"
                      onClick={() =>
                        one.state === "connected"
                          ? arrive(one)
                          : void run(one.name, known(one.id))
                      }
                    >
                      {one.state === "connected" ? "Open…" : "Connect"}
                    </button>
                  </li>
                ))}
              </ul>
            </div>
            <div className="modal__actions">
              <button type="button" className="btn btn--default btn--sm" onClick={() => setView({ kind: "hosts" })}>
                Add an environment…
              </button>
            </div>
          </>
        )}
        {shown === "hosts" && (
          <ConnectHost
            environments={environments}
            copy={copy}
            onConnect={(input, name, sawCopy) => void run(name, toHost(input), sawCopy)}
            onPair={() => setView({ kind: "pair" })}
            onBack={toList}
          />
        )}
        {shown === "pair" && (
          <PairHost
            onPair={(code, address) => void run("Pair", () => api.pairEnvironment(code, address))}
            onBack={() => setView({ kind: "hosts" })}
          />
        )}
        {connection && (
          <ConnectSteps
            name={connection.name}
            step={step}
            approval={approval}
            failure={failure}
            refusedHost={refused?.host ?? null}
            onCancel={cancel}
            onRetry={() => void run(connection.name, connection.call, connection.copies)}
            onConfirmKey={(confirmedKey, confirmedHost) =>
              void run(connection.name, connection.call, connection.copies, {
                confirmedKey,
                confirmedHost,
              })
            }
            onSignIn={(input) => {
              if (!refused) return;
              const call = corrected(refused, input);
              void run(connection.name, call, connection.copies, {}, refused);
            }}
            onUpdateNow={() =>
              void run(connection.name, connection.call, connection.copies, { updateNow: true })
            }
            onBack={() => {
              // A connection that waits for an update still tries.
              if (connecting) void api.disconnectEnvironment(connecting).catch(() => {});
              setConnecting(null);
              setView({ kind: "list" });
            }}
          />
        )}
        {view.kind === "setup" && current && (
          <FirstSetup
            environment={current}
            choice={copy}
            error={view.error}
            onCopy={() => void copyTo(current.id, current.name)}
            onSkip={() => choose(current.id)}
          />
        )}
        {view.kind === "project" &&
          current &&
          (current.host?.locked ? (
            <div className="modal__body">
              <LockedSecrets environment={current.id} name={current.name} />
            </div>
          ) : (
            <ChooseProject
              environment={current}
              left={view.left}
              onOpen={onOpen}
              onBack={() => setView({ kind: "list" })}
            />
          ))}
      </div>
    </div>
  );
}
