/**
 * Connect to a remote environment and choose a project in it
 * (`../../../specifications/ui/RNU-remote-environments-ui.md` RNU-FR-ENTR …
 * RNU-FR-BRWS).
 */
import { useEffect, useRef, useState } from "react";

import * as api from "../../api";
import { onEnvironmentChanged } from "../../environmentEvents";
import { useModalFocus } from "../../hooks/useModalFocus";
import { logInfo, logWarn } from "../../logging";
import { useEnvironments, useEnvironmentsLoaded } from "../../state/environments";
import type {
  ConnectAnswer,
  ConnectInput,
  Environment,
  EnvironmentFailure,
  EnvironmentStep,
  ProjectHandle,
} from "../../types";
import { AddEnvironment } from "./AddEnvironment";
import { ChooseProject } from "./ChooseProject";
import { ConnectSteps } from "./ConnectSteps";
import { sentenceOf, STATE_TEXT, TRANSPORT_TEXT } from "./environmentText";
import { FirstSetup } from "./FirstSetup";
import { LockedSecrets } from "./LockedSecrets";

interface EnvironmentDialogProps {
  onOpen: (handle: ProjectHandle) => void;
  onClose: () => void;
}

type View =
  | { kind: "list" }
  | { kind: "add" }
  | { kind: "connect"; name: string; call: Call }
  | { kind: "setup"; id: string }
  | { kind: "project"; id: string };

/** What a second try adds to the first one. */
type More = Pick<ConnectInput, "confirmedKey" | "updateNow">;
type Call = (more: More) => Promise<ConnectAnswer>;

const failed = (reason: unknown): EnvironmentFailure => ({
  code: "environment_failed",
  message: sentenceOf(reason),
  fatal: true,
});

export function EnvironmentDialog({ onOpen, onClose }: EnvironmentDialogProps) {
  const environments = useEnvironments();
  const loaded = useEnvironmentsLoaded();
  const [view, setView] = useState<View>({ kind: "list" });
  const [step, setStep] = useState<EnvironmentStep | null>(null);
  const [approval, setApproval] = useState<string | null>(null);
  const [failure, setFailure] = useState<EnvironmentFailure | null>(null);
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

  const arrive = (environment: Environment) => {
    setConnecting(null);
    const fresh = environment.host && !environment.host.hasSettings && !environment.host.locked;
    setView({ kind: fresh ? "setup" : "project", id: environment.id });
  };

  const run = async (name: string, call: Call, more: More = {}) => {
    const mine = ++attempt.current;
    setStep(null);
    setApproval(null);
    setFailure(null);
    setView({ kind: "connect", name, call });
    let answer: ConnectAnswer;
    try {
      answer = await call(more);
    } catch (reason) {
      answer = { environment: null, sshHost: null, failure: failed(reason) };
    }
    if (mine !== attempt.current) return;
    if (answer.failure || !answer.environment) {
      const why = answer.failure ?? failed("");
      logWarn(["frontend"], "an environment was not reached", { code: why.code });
      // The host is saved now, so the next try does not save it again.
      const next = answer.environment
        ? known(answer.environment.id)
        : answer.sshHost
          ? toHost({ sshHost: answer.sshHost })
          : call;
      setView({ kind: "connect", name, call: next });
      setFailure(why);
      return;
    }
    logInfo(["frontend"], "an environment is connected", {});
    arrive(answer.environment);
  };

  const toHost =
    (input: ConnectInput): Call =>
    (more) => {
      setConnecting(null);
      return api.connectEnvironment({ ...input, ...more });
    };
  const known =
    (id: string): Call =>
    (more) => {
      setConnecting(id);
      return api.connectEnvironment({ environment: id, ...more });
    };

  const current =
    view.kind === "setup" || view.kind === "project"
      ? (environments.find((one) => one.id === view.id) ?? null)
      : null;
  // With nothing to choose from, the first thing to do is to add one.
  const shown = view.kind === "list" && loaded && environments.length === 0 ? "add" : view.kind;

  const title = {
    list: "Remote environments",
    add: "Add an environment",
    connect: view.kind === "connect" ? view.name : "",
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
              <button type="button" className="btn btn--default btn--sm" onClick={() => setView({ kind: "add" })}>
                Add an environment…
              </button>
            </div>
          </>
        )}
        {shown === "add" && (
          <AddEnvironment
            onConnect={(input, name) => void run(name, toHost(input))}
            onPair={(code, address) => void run("Pair", () => api.pairEnvironment(code, address))}
            onBack={environments.length > 0 ? () => setView({ kind: "list" }) : null}
          />
        )}
        {view.kind === "connect" && (
          <ConnectSteps
            name={view.name}
            step={step}
            approval={approval}
            failure={failure}
            onCancel={cancel}
            onRetry={() => void run(view.name, view.call)}
            onConfirmKey={(confirmedKey) => void run(view.name, view.call, { confirmedKey })}
            onUpdateNow={() => void run(view.name, view.call, { updateNow: true })}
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
            onDone={() => setView({ kind: "project", id: current.id })}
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
              onOpen={onOpen}
              onBack={() => setView({ kind: "list" })}
            />
          ))}
      </div>
    </div>
  );
}
