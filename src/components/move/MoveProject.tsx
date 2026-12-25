/**
 * The move dialog (`../../../specifications/ui/MPU-move-project-ui.md`): choose a
 * computer or a new VM, and follow the move there.
 */
import { useEffect, useId, useRef, useState } from "react";

import * as api from "../../api";
import { useModalFocus } from "../../hooks/useModalFocus";
import { logWarn } from "../../logging";
import { loadAppPreferences, patchAppPreferences } from "../../state/appPreferences";
import { parseAddress } from "../../state/environmentAddress";
import { useEnvironments, useEnvironmentsLoaded } from "../../state/environments";
import type { MoveBlocker, MoveFailure, SettingsLeft } from "../../types";
import { chosenOf, NewVm, useNewVm } from "../cloud/NewVm";
import { hourText, machineText, sizeText, vmNameOf } from "../cloud/needModel";
import { AllMatches, matchesTitle } from "../cloud/Offers";
import { useVmCreation } from "../cloud/useVmCreation";
import { inputOf } from "../environments/ConnectHost";
import { ConnectSteps } from "../environments/ConnectSteps";
import { FirstSetup, useCopyChoice } from "../environments/FirstSetup";
import { LockedSecrets } from "../environments/LockedSecrets";
import { PairHost } from "../environments/PairHost";
import { useConnection } from "../environments/useConnection";
import { MoveFailed } from "./MoveFailed";
import { MoveBlockers, MoveSummary, type NewVmStep } from "./MoveParts";
import { MoveRuns } from "./MoveRuns";
import type { BlockerAction } from "./moveText";
import { failureOf, useMove, useMoveCheck } from "./useMove";
import { CopyConsent, useDestinations, YourComputers } from "./YourComputers";

type Part = "computers" | "vm";

/** Another step in place of the choice. A move that runs stands before each one. */
type View =
  | { kind: "choose" }
  | { kind: "pair" }
  | { kind: "matches" }
  | { kind: "setup"; id: string; error: string }
  | { kind: "locked"; id: string };

export interface MovedProject {
  /** The project id on the destination. */
  project: string;
  /** What the author calls the destination, or `null` for this computer. */
  place: string | null;
  /** What the author must do again there. */
  left: readonly SettingsLeft[];
}

interface MoveProjectProps {
  /** The project of the window: a path, or an address in an environment. */
  projectId: string;
  projectName: string;
  /** Write the pending edits. `false` where one cannot be written. */
  beforeMove: () => Promise<boolean>;
  /** Show the project on the destination in this window. It rejects where that fails. */
  onMoved: (moved: MovedProject) => Promise<void>;
  /** A move that runs keeps the dialog. */
  onBusy: (busy: boolean) => void;
  onOpenRun: (runId: string) => void;
  onCommit: () => void;
  onClose: () => void;
}

/** A VM of this dialog that is there already. */
interface OwnVm {
  id: string;
  step: NewVmStep;
  price: string;
  name: string;
}

export function MoveProject(props: MoveProjectProps) {
  const [last, setLast] = useState<string | null>(null);
  const loaded = useEnvironmentsLoaded();
  useEffect(() => {
    let live = true;
    void loadAppPreferences()
      .then((stored) => stored.lastMoveDestination ?? "")
      .catch(() => "")
      .then((stored) => live && setLast(stored));
    return () => {
      live = false;
    };
  }, []);
  // The first choice depends on both, so the dialog does not change under the author.
  return last === null || !loaded ? null : <MoveDialog {...props} last={last} />;
}

function MoveDialog({
  projectId,
  projectName,
  beforeMove,
  onMoved,
  onBusy,
  onOpenRun,
  onCommit,
  onClose,
  last,
}: MoveProjectProps & { last: string }) {
  const from = parseAddress(projectId)?.environment ?? null;
  const environments = useEnvironments();
  const nameOf = (id: string) =>
    id === "laptop" ? "this computer" : (environments.find((one) => one.id === id)?.name ?? "the host");

  const { move, ready, isMoving, start, cancel, forget } = useMove(projectId);
  const vm = useNewVm(projectId);
  const creation = useVmCreation();
  const [ownVm, setOwnVm] = useState<OwnVm | null>(null);
  const [view, setView] = useState<View>({ kind: "choose" });
  const [picksPart, setPart] = useState<Part | null>(null);
  /** The author looks at the destinations while something stops the move. */
  const [showsPlaces, setShowsPlaces] = useState(false);
  const [openFailure, setOpenFailure] = useState<MoveFailure | null>(null);
  const [cancelling, setCancelling] = useState(false);
  /** The edits are written, and the move starts then. */
  const [starting, setStarting] = useState(false);
  const left = useRef<readonly SettingsLeft[]>([]);
  const copy = useCopyChoice();

  const idle = !isMoving && !creation.making && !move;
  const { check, failure: checkFailure, read, isBlocked } = useMoveCheck(
    projectId,
    ready && idle,
    beforeMove,
  );

  const destinations = useDestinations({
    environments,
    from,
    laptopCopy: check?.laptopCopy,
    last,
  });
  const { pick } = destinations;
  const isProvider = vm.kinds.providers.some((one) => one.id === last);
  // MPU-FR-GMOC: with nothing to choose from, a new VM is the way.
  const hasNoPlace = destinations.read && pick.rows.length === 0;
  const part: Part = picksPart ?? (isProvider || hasNoPlace ? "vm" : "computers");
  const chosenVm = chosenOf(vm);
  useEffect(() => {
    if (isProvider) vm.need.select(last);
    // The last provider is selected one time.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [isProvider]);

  const remember = (lastMoveDestination: string) =>
    void patchAppPreferences({ lastMoveDestination }).catch((reason) => {
      logWarn(["frontend"], "the last destination was not kept", { error: String(reason) });
    });

  const go = async (to: string, newFolder = false) => {
    setView({ kind: "choose" });
    setOpenFailure(null);
    setCancelling(false);
    setStarting(true);
    const canStart = await beforeMove();
    if (canStart) {
      if (to !== "laptop") remember(to);
      void start(to, newFolder);
    }
    setStarting(false);
  };

  const connection = useConnection({
    copy,
    onArrive: (environment) => {
      const { host, id } = environment;
      if (host?.locked) setView({ kind: "locked", id });
      else if (host && !host.hasSettings) setView({ kind: "setup", id, error: "" });
      else void go(id);
    },
    onCopied: (id, notCopied) => {
      left.current = notCopied;
      setOwnVm((now) => now && { ...now, step: { ...now.step, step: null } });
      void go(id);
    },
    onCopyFailed: (id, error) => setView({ kind: "setup", id, error }),
  });
  const { making } = connection;

  const createVm = async () => {
    if (!chosenVm) return;
    const { offer, label, providerId } = chosenVm;
    const name = vmNameOf(projectName);
    remember(providerId);
    const made = await creation.create(chosenVm, name, vm.need.need, projectId);
    if (!made) {
      // The price or the capacity can be the reason.
      vm.need.again();
      return;
    }
    setOwnVm({
      id: made.host.id,
      step: { provider: label, size: sizeText(offer), step: "settings" },
      price: hourText(offer),
      name: made.environment.name,
    });
    void connection.copyTo(made.environment.id, made.environment.name);
  };

  const submit = () => {
    if (part === "vm") return void createVm();
    const { choice } = pick;
    if (!choice) return;
    if (choice.kind === "laptop") return void go("laptop");
    if (choice.kind === "environment") {
      const environment = environments.find((one) => one.id === choice.id);
      if (environment) connection.toEnvironment(environment);
      return;
    }
    connection.toHost(choice.name, inputOf(choice), true);
  };

  // The project is there. The window goes to it one time, and a try after a
  // failure is an act of the author.
  const opened = move?.opened;
  const open = async () => {
    if (!move?.opened) return;
    setOpenFailure(null);
    try {
      await onMoved({
        project: move.opened.project,
        place: move.to === "laptop" ? null : nameOf(move.to),
        left: [...left.current, ...move.opened.left],
      });
      onClose();
    } catch (reason) {
      logWarn(["frontend", "remote"], "a moved project did not open here", {});
      setOpenFailure(failureOf(reason));
    }
  };
  const openRef = useRef(open);
  openRef.current = open;
  useEffect(() => {
    if (opened) void openRef.current();
  }, [opened]);

  const deleteVm = async () => {
    if (!ownVm) return;
    await api.deleteCloudHost(ownVm.id);
    setOwnVm(null);
  };
  const failure = move?.failure ?? null;
  const isCancelled = failure?.code === "move_cancelled";
  useEffect(() => {
    if (!isCancelled) return;
    // The host forgets the transfer first, and then its VM goes.
    void deleteVm()
      .catch((reason) =>
        logWarn(["frontend", "remote"], "a VM was not deleted", { code: failureOf(reason).code }),
      )
      .finally(onClose);
    // The end of the move closes the dialog.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [isCancelled]);
  // What stops the move shows as before its start.
  const isBlockedHere = failure?.code === "move_blocked" && !failure.copy;
  useEffect(() => {
    if (isBlockedHere) forget();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [isBlockedHere]);

  const vmStep: NewVmStep | null = creation.making
    ? {
        provider: creation.making.chosen.label,
        size: sizeText(creation.making.chosen.offer),
        step: creation.phase === "create_vm" ? "create" : "set_up",
        detail: creation.detail,
      }
    : (ownVm?.step ?? null);
  const copiesToVm = ownVm !== null && making !== null && !connection.failure;
  const isRunning =
    creation.making !== null ||
    copiesToVm ||
    starting ||
    isMoving ||
    isCancelled ||
    (Boolean(opened) && !openFailure);
  const isBusy = isRunning || connection.isTrying;
  const onBusyRef = useRef(onBusy);
  onBusyRef.current = onBusy;
  useEffect(() => {
    onBusyRef.current(isBusy);
    return () => onBusyRef.current(false);
  }, [isBusy]);

  const cancelRun = () => {
    setCancelling(true);
    if (creation.making) return creation.cancel();
    if (!copiesToVm) return cancel();
    connection.cancel();
    void deleteVm()
      .catch((reason) =>
        logWarn(["frontend", "remote"], "a VM was not deleted", { code: failureOf(reason).code }),
      )
      .finally(onClose);
  };

  const dialogRef = useRef<HTMLDivElement>(null);
  const leave = () => {
    if (connection.isTrying) connection.cancel();
    onClose();
  };
  // MPU-FR-QAXE: only the button ends a move that runs.
  useModalFocus(dialogRef, isRunning ? null : leave, { capture: true });
  const shown = isRunning
    ? "runs"
    : openFailure || failure
      ? "failed"
      : making
        ? "connect"
        : view.kind;
  useEffect(() => {
    if (document.activeElement === document.body) dialogRef.current?.focus();
  }, [shown]);

  const act = (action: BlockerAction, { runId }: MoveBlocker) => {
    if ((action === "run" || action === "answer") && runId) onOpenRun(runId);
    else if (action === "commit") onCommit();
    else if (action === "pause")
      void api
        .pauseFactory("author")
        .then(() => read(true))
        .catch((reason) =>
          logWarn(["frontend"], "the factory was not paused", { code: failureOf(reason).code }),
        );
  };

  const titleId = useId();
  const current = view.kind === "setup" || view.kind === "locked" ? view.id : null;
  const environment = environments.find((one) => one.id === current);
  const destination = move
    ? nameOf(move.to)
    : (ownVm?.name ?? (creation.making ? "a new VM" : (making?.name ?? "")));
  const isDiverged = Boolean(failure?.diverged?.length);
  const title =
    shown === "runs"
      ? `Moving ${projectName} to ${destination}`
      : shown === "failed" && isDiverged
        ? `${capital(destination)} has another copy of ${projectName}`
        : shown === "matches" && vm.need.need
          ? matchesTitle(vm.need.need)
          : `Move ${projectName}`;
  const steps = connection.steps(() => setView({ kind: "choose" }));
  const hasList = !isBlocked || showsPlaces;

  return (
    <div className="scrim env-dialog__scrim">
      <div
        ref={dialogRef}
        className="modal env-dialog"
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        tabIndex={-1}
      >
        <div className="modal__head">
          <div className="modal__title" id={titleId}>
            {title}
          </div>
          {!isRunning && (
            <button type="button" className="btn btn--ghost btn--sm" aria-label="Close" onClick={leave}>
              ✕
            </button>
          )}
        </div>
        {shown === "runs" && (
          <MoveRuns
            move={move}
            vm={vmStep}
            price={creation.making ? hourText(creation.making.chosen.offer) : ownVm?.price}
            place={vmStep && !move ? vmNameOf(projectName) : destination}
            from={from}
            cancelling={cancelling || creation.cancelling}
            onCancel={cancelRun}
          />
        )}
        {shown === "failed" && (
          <MoveFailed
            failure={openFailure ?? (failure as MoveFailure)}
            isThere={openFailure !== null}
            place={destination}
            source={from ? nameOf(from) : "this computer"}
            vm={ownVm && { name: ownVm.name, price: ownVm.price }}
            onDeleteVm={deleteVm}
            onRetry={() => (openFailure ? void open() : move && void go(move.to))}
            onNewFolder={() => move && void go(move.to, true)}
            onClose={onClose}
            onBack={() => {
              if (openFailure) return onClose();
              // The VM is a usual environment from now, and its row is in the list.
              setOwnVm(null);
              setPart("computers");
              forget();
            }}
          />
        )}
        {shown === "connect" && steps && <ConnectSteps {...steps} />}
        {shown === "pair" && (
          <PairHost onPair={connection.pair} onBack={() => setView({ kind: "choose" })} />
        )}
        {view.kind === "setup" && shown === "setup" && environment && (
          <FirstSetup
            environment={environment}
            choice={copy}
            error={view.error}
            onCopy={() => void connection.copyTo(environment.id, environment.name)}
            onSkip={() => {
              setOwnVm((now) => now && { ...now, step: { ...now.step, step: null } });
              void go(environment.id);
            }}
          />
        )}
        {shown === "locked" && environment && (
          <div className="modal__body">
            <LockedSecrets
              environment={environment.id}
              name={environment.name}
              onReset={() => void go(environment.id)}
            />
          </div>
        )}
        {shown === "matches" && vm.need.need && (
          <AllMatches
            state={vm.need}
            need={vm.need.need}
            onBack={() => setView({ kind: "choose" })}
            onUse={() => setView({ kind: "choose" })}
          />
        )}
        {shown === "choose" && (
          <>
            <div className="modal__body env-dialog__scroll move-body">
              {isBlocked && (
                <div className="move-chosen">
                  <span className="move-chosen__name">
                    {part === "vm" ? "New VM" : (pick.choice?.name ?? "No destination")}
                  </span>
                  <span className="move-chosen__note">
                    {part === "vm"
                      ? chosenVm && machineText(chosenVm.offer)
                      : pick.row?.address}
                  </span>
                  <button
                    type="button"
                    className="btn btn--ghost btn--sm"
                    aria-expanded={showsPlaces}
                    onClick={() => setShowsPlaces((prev) => !prev)}
                  >
                    {showsPlaces ? "Hide" : "Change…"}
                  </button>
                </div>
              )}
              {hasList && (
                <>
                  <PartChoice part={part} onChange={setPart} />
                  {part === "computers" ? (
                    <YourComputers
                      destinations={destinations}
                      onPair={() => setView({ kind: "pair" })}
                    />
                  ) : (
                    <NewVm vm={vm} onAll={() => setView({ kind: "matches" })} />
                  )}
                </>
              )}
              {check && isBlocked && <MoveBlockers blockers={check.blockers} onAct={act} />}
              {check && !isBlocked && <MoveSummary check={check} isRemote={from !== null} />}
              {!check && !checkFailure && (
                <p className="env-note" role="status">
                  Checking the project…
                </p>
              )}
              {checkFailure && (
                <p className="env-note env-note--error" role="alert">
                  {checkFailure.message}{" "}
                  <button type="button" className="btn btn--default btn--sm" onClick={() => void read()}>
                    Try again
                  </button>
                </p>
              )}
              {creation.failure && part === "vm" && (
                <p className="env-note env-note--error" role="alert">
                  {creation.failure.message}
                </p>
              )}
              {!isBlocked && (part === "vm" || destinations.isNew) && (
                <CopyConsent copy={copy}>
                  {part === "computers" && (
                    <>
                      installs its service in <code>~/.synthesis-host</code> on the host, and{" "}
                    </>
                  )}
                </CopyConsent>
              )}
              {!isBlocked && check && (
                <p className="env-note">
                  {from
                    ? `The copy on ${nameOf(from)} stays there.`
                    : "The copy on this computer stays as it is."}{" "}
                  Nothing is pushed to the Git remote.
                </p>
              )}
            </div>
            <div className="modal__actions">
              <button type="button" className="btn btn--ghost btn--sm" onClick={leave}>
                Cancel
              </button>
              <button
                type="button"
                className="btn btn--primary btn--sm"
                disabled={!check || isBlocked || !(part === "vm" ? chosenVm : pick.choice)}
                onClick={submit}
              >
                {part === "vm"
                  ? chosenVm
                    ? `Create VM and move, ${hourText(chosenVm.offer)}`
                    : "Create VM and move"
                  : pick.choice
                    ? `Move to ${pick.choice.kind === "laptop" ? "this computer" : pick.choice.name}`
                    : "Move"}
              </button>
            </div>
          </>
        )}
      </div>
    </div>
  );
}

const capital = (text: string) => `${text[0]?.toUpperCase() ?? ""}${text.slice(1)}`;

const PARTS: readonly [Part, string][] = [
  ["computers", "Your computers"],
  ["vm", "New VM"],
];

/** MPU-FR-GMOC. */
function PartChoice({ part, onChange }: { part: Part; onChange: (part: Part) => void }) {
  const id = useId();
  return (
    <div className="set-segments move-parts" role="radiogroup" aria-label="Kind of destination">
      {PARTS.map(([key, text]) => (
        <label key={key} className="set-segments__choice">
          <input
            type="radio"
            name={`${id}-part`}
            checked={part === key}
            onChange={() => onChange(key)}
          />
          <span>{text}</span>
        </label>
      ))}
    </div>
  );
}
