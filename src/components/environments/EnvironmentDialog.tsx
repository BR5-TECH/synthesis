/**
 * Connect to a remote environment and choose a project in it
 * (`../../../specifications/ui/RNU-remote-environments-ui.md` RNU-FR-ENTR …
 * RNU-FR-YSNW, RNU-FR-JQTP).
 */
import { useEffect, useRef, useState } from "react";

import { useKeepsFocus } from "../../hooks/useKeepsFocus";
import { useModalFocus } from "../../hooks/useModalFocus";
import { useEnvironments, useEnvironmentsLoaded } from "../../state/environments";
import type { Environment, HostNeed, ProjectHandle, SettingsLeft } from "../../types";
import { hourText, sizeText } from "../cloud/needModel";
import { PartChoice, type Part } from "../cloud/PartChoice";
import type { ChosenOffer } from "../cloud/useNeed";
import { deleteOwnVm, OwnVmBox, type VmThatStays } from "../cloud/OwnVm";
import { useVmCreation } from "../cloud/useVmCreation";
import type { NewVmStep } from "../move/MoveParts";
import { MoveRuns } from "../move/MoveRuns";
import { ChooseProject } from "./ChooseProject";
import { ConnectHost } from "./ConnectHost";
import { ConnectSteps } from "./ConnectSteps";
import { CreateVm } from "./CreateVm";
import { STATE_TEXT, TRANSPORT_TEXT } from "./environmentText";
import { FirstSetup, useCopyChoice } from "./FirstSetup";
import { LockedSecrets } from "./LockedSecrets";
import { PairHost } from "./PairHost";
import { useConnection } from "./useConnection";

interface EnvironmentDialogProps {
  onOpen: (handle: ProjectHandle) => void;
  onClose: () => void;
  /**
   * RNU-FR-JQTP: what the dialog starts with: the host list, or the connection
   * to one environment. Absent for the saved environments.
   */
  start?: "hosts" | Environment;
}

type View =
  | { kind: "list" }
  | { kind: "hosts" }
  | { kind: "pair" }
  | { kind: "setup"; id: string; error: string }
  | { kind: "project"; id: string; left: readonly SettingsLeft[] };

export function EnvironmentDialog({ onOpen, onClose, start }: EnvironmentDialogProps) {
  const environments = useEnvironments();
  const loaded = useEnvironmentsLoaded();
  const [view, setView] = useState<View>({ kind: start === "hosts" ? "hosts" : "list" });
  const copy = useCopyChoice();
  /** The VM that this dialog made, until its settings are copied. */
  const [ownVm, setOwnVm] = useState<(VmThatStays & { step: NewVmStep }) | null>(null);
  const [vmError, setVmError] = useState("");
  const dialogRef = useRef<HTMLDivElement>(null);

  const choose = (id: string, left: readonly SettingsLeft[] = []) => {
    // The VM is an environment of the author from now.
    setOwnVm(null);
    setView({ kind: "project", id, left });
  };

  const arrive = (environment: Environment) => {
    const isFresh = environment.host && !environment.host.hasSettings && !environment.host.locked;
    if (isFresh) setView({ kind: "setup", id: environment.id, error: "" });
    else choose(environment.id);
  };

  const connection = useConnection({
    copy,
    onArrive: arrive,
    onCopied: choose,
    onCopyFailed: (id, error) => setView({ kind: "setup", id, error }),
  });
  const { making, failure, isTrying } = connection;
  const [part, setPart] = useState<Part>("computers");
  const creation = useVmCreation();
  const copiesToVm = ownVm !== null && making !== null && !failure;
  const makesVm = creation.making !== null || copiesToVm;
  const createVm = async (chosen: ChosenOffer, name: string, need: HostNeed | null) => {
    const made = await creation.create(chosen, name, need, null);
    if (!made) return;
    setOwnVm({
      id: made.host.id,
      name: made.host.name,
      step: { provider: chosen.label, size: sizeText(chosen.offer), step: "settings" },
      price: hourText(chosen.offer),
    });
    void connection.copyTo(made.environment, made.host.name);
  };
  const cancelVm = () => {
    if (creation.making) return creation.cancel();
    connection.cancel();
    if (!ownVm) return;
    void deleteOwnVm(ownVm).then((refusal) => {
      if (refusal === null) setOwnVm(null);
      else setVmError(refusal);
    });
  };
  const toStart = () => setView({ kind: "list" });
  const cancelRef = useRef<() => void>(() => {});
  cancelRef.current = () => {
    connection.cancel();
    toStart();
  };
  // Only the button of the steps ends a VM that is made.
  useModalFocus(
    dialogRef,
    makesVm ? null : () => (isTrying ? cancelRef.current() : onClose()),
    { capture: true },
  );

  // A step takes its controls with it. A step that has a first choice takes the focus
  // from the dialog.
  useKeepsFocus(dialogRef);

  const begun = useRef(false);
  useEffect(() => {
    if (begun.current || !start || start === "hosts") return;
    begun.current = true;
    if (start.state === "connected") arrive(start);
    else connection.toEnvironment(start);
    // The dialog starts one time.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const current =
    view.kind === "setup" || view.kind === "project"
      ? (environments.find((one) => one.id === view.id) ?? null)
      : null;
  // With nothing to choose from, the first thing to do is to add one.
  const first = view.kind === "list" && loaded && environments.length === 0 ? "hosts" : view.kind;
  const shown = makesVm ? "vm" : making ? "connect" : first;
  const toList = environments.length > 0 ? () => setView({ kind: "list" }) : null;
  const steps = connection.steps(toStart);

  const title = {
    list: "Remote environments",
    hosts: part === "vm" ? "New VM" : "Connect to a host",
    pair: "Connect with a pairing code",
    vm: `Creating ${creation.making?.name ?? making?.name ?? "the VM"}`,
    connect: making?.name ?? "",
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
          {!makesVm && (
            <button
              type="button"
              className="btn btn--ghost btn--sm"
              aria-label="Close"
              onClick={() => {
                if (isTrying) connection.cancel();
                onClose();
              }}
            >
              ✕
            </button>
          )}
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
                        one.state === "connected" ? arrive(one) : connection.toEnvironment(one)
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
        {/* A VM whose settings are not copied yet. It costs, so the author sees it. */}
        {ownVm && !makesVm && shown !== "project" && (
          <OwnVmBox
            vm={ownVm}
            error={vmError}
            onDeleted={() => {
              setOwnVm(null);
              setVmError("");
              toStart();
            }}
          />
        )}
        {shown === "vm" && (
          <MoveRuns
            move={null}
            vm={
              creation.making
                ? {
                    provider: creation.making.chosen.label,
                    size: sizeText(creation.making.chosen.offer),
                    step: creation.phase === "create_vm" ? "create" : "set_up",
                    detail: creation.detail,
                  }
                : (ownVm?.step ?? null)
            }
            price={creation.making ? hourText(creation.making.chosen.offer) : ownVm?.price}
            place={null}
            from={null}
            cancelling={creation.cancelling}
            onCancel={cancelVm}
          />
        )}
        {shown === "hosts" && part === "vm" && (
          <CreateVm
            copy={copy}
            failure={creation.failure}
            onCreate={(chosen, name, need) => void createVm(chosen, name, need)}
            onBack={toList}
          >
            <PartChoice part={part} onChange={setPart} />
          </CreateVm>
        )}
        {shown === "hosts" && part === "computers" && (
          <ConnectHost
            environments={environments}
            copy={copy}
            onConnect={(input, name, sawCopy) => connection.toHost(name, input, sawCopy)}
            onPair={() => setView({ kind: "pair" })}
            onBack={toList}
          >
            <PartChoice part={part} onChange={setPart} />
          </ConnectHost>
        )}
        {shown === "pair" && (
          <PairHost
            onPair={connection.pair}
            onBack={() => setView({ kind: "hosts" })}
          />
        )}
        {shown === "connect" && steps && <ConnectSteps {...steps} />}
        {shown === "setup" && view.kind === "setup" && current && (
          <FirstSetup
            environment={current}
            choice={copy}
            error={view.error}
            onCopy={() => void connection.copyTo(current.id, current.name)}
            onSkip={() => choose(current.id)}
          />
        )}
        {shown === "project" &&
          view.kind === "project" &&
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
