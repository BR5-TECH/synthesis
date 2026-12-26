/**
 * The move dialog (`../../../specifications/ui/MPU-move-project-ui.md`): choose a
 * computer or a new VM, and follow the move there.
 */
import { useEffect, useId, useRef, useState } from "react";

import * as api from "../../api";
import { useKeepsFocus } from "../../hooks/useKeepsFocus";
import { useModalFocus } from "../../hooks/useModalFocus";
import { logWarn } from "../../logging";
import { loadAppPreferences, patchAppPreferences } from "../../state/appPreferences";
import { parseAddress } from "../../state/environmentAddress";
import { showVmStays } from "../../state/moveToast";
import { useEnvironments, useEnvironmentsLoaded } from "../../state/environments";
import type { Environment, MoveBlocker, MoveFailure, SettingsLeft } from "../../types";
import { PartChoice, type Part } from "../cloud/PartChoice";
import { chosenOf, NewVm, useNewVm } from "../cloud/NewVm";
import { hourText, machineText, sizeText, vmNameOf } from "../cloud/needModel";
import { AllMatches, matchesTitle } from "../cloud/Offers";
import { deleteOwnVm, OwnVmBox, type VmThatStays } from "../cloud/OwnVm";
import { useVmCreation } from "../cloud/useVmCreation";
import { inputOf } from "../environments/ConnectHost";
import { ConnectSteps } from "../environments/ConnectSteps";
import { sentenceOf } from "../environments/environmentText";
import { FirstSetup, useCopyChoice } from "../environments/FirstSetup";
import { LockedSecrets } from "../environments/LockedSecrets";
import { PairHost } from "../environments/PairHost";
import { useConnection } from "../environments/useConnection";
import { MoveFailed } from "./MoveFailed";
import { MoveBlockers, MoveSummary, type NewVmStep } from "./MoveParts";
import { MoveRuns } from "./MoveRuns";
import { placeTitle, type BlockerAction } from "./moveText";
import { failureOf, useMove, useMoveCheck } from "./useMove";
import { CopyConsent, useDestinations, YourComputers } from "./YourComputers";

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
interface OwnVm extends VmThatStays {
  step: NewVmStep;
}

/**
 * MPU-FR-CVUD: what the author chose before a blocker took them to another surface.
 * The next dialog of the project takes it.
 */
let kept: { project: string; part: Part; row: string | null; provider: string | null } | null = null;

const takeKept = (project: string) => {
  const one = kept?.project === project ? kept : null;
  kept = null;
  return one;
};

export const resetKeptDestinationForTest = (): void => {
  kept = null;
};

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
  /** Why its delete did not work. */
  const [vmError, setVmError] = useState("");
  const [before] = useState(() => takeKept(projectId));
  const [view, setView] = useState<View>({ kind: "choose" });
  const [picksPart, setPart] = useState<Part | null>(before?.part ?? null);
  /** The author looks at the destinations while something stops the move. */
  const [showsPlaces, setShowsPlaces] = useState(false);
  const [openFailure, setOpenFailure] = useState<MoveFailure | null>(null);
  const [cancelling, setCancelling] = useState(false);
  /** The edits are written, and the move starts then. */
  const [starting, setStarting] = useState(false);
  /** The author cancelled before the move started. */
  const cancelsStart = useRef(false);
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
    kept: before?.row ?? null,
  });
  const { pick } = destinations;
  const isProvider = vm.kinds.providers.some((one) => one.id === last);
  // MPU-FR-GMOC: with nothing to choose from, a new VM is the way.
  const hasNoPlace = destinations.read && pick.rows.length === 0;
  const part: Part = picksPart ?? (isProvider || hasNoPlace ? "vm" : "computers");
  const { kinds, providers, error: kindsError } = vm.kinds;
  // The dialog shows its part when it knows which one, so that it does not change
  // under the author.
  const isSettled =
    picksPart !== null ||
    (destinations.read &&
      (last === "" ||
        environments.some((one) => one.id === last) ||
        kinds !== null ||
        kindsError !== ""));
  const chosenVm = chosenOf(vm);
  const firstProvider =
    before?.provider ?? (providers.some((one) => one.id === last) ? last : null);
  useEffect(() => {
    if (firstProvider) vm.need.select(firstProvider);
    // The last provider is selected one time.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [firstProvider]);

  const remember = (lastMoveDestination: string) =>
    void patchAppPreferences({ lastMoveDestination }).catch((reason) => {
      logWarn(["frontend"], "the last destination was not kept", { error: String(reason) });
    });

  const go = async (to: string, newFolder = false) => {
    setView({ kind: "choose" });
    setOpenFailure(null);
    setCancelling(false);
    setStarting(true);
    cancelsStart.current = false;
    try {
      const canStart = await beforeMove();
      if (cancelsStart.current) return void endCancelled();
      if (canStart) {
        if (to !== "laptop") remember(to);
        void start(to, newFolder);
      } else if (ownVmRef.current) {
        // The dialog closes for the edit that could not be written.
        showVmStays(ownVmRef.current.name, ownVmRef.current.price);
      }
    } catch (reason) {
      logWarn(["frontend"], "the edits were not written before a move", {
        error: String(reason),
      });
      setOpenFailure({ code: "move_not_started", message: sentenceOf(reason) });
    } finally {
      setStarting(false);
    }
  };

  const arrive = ({ host, id }: Environment) => {
    if (host?.locked) setView({ kind: "locked", id });
    else if (host && !host.hasSettings) setView({ kind: "setup", id, error: "" });
    else void go(id);
  };
  const connection = useConnection({
    copy,
    onArrive: arrive,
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
      name: made.host.name,
    });
    void connection.copyTo(made.environment, made.host.name);
  };

  const submit = () => {
    if (part === "vm") return void createVm();
    const { choice } = pick;
    if (!choice) return;
    if (choice.kind === "laptop") return void go("laptop");
    if (choice.kind === "environment") {
      const environment = environments.find((one) => one.id === choice.id);
      if (environment?.state === "connected") arrive(environment);
      else if (environment) connection.toEnvironment(environment);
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

  const ownVmRef = useRef(ownVm);
  ownVmRef.current = ownVm;
  /** Nothing runs any more. The dialog closes when the VM of this move is gone too. */
  const endCancelled = async () => {
    const one = ownVmRef.current;
    const refusal = one && (await deleteOwnVm(one));
    if (!refusal) return onClose();
    // The VM still costs, so the author reads it here.
    setVmError(refusal);
    setCancelling(false);
    setPart("computers");
    forget();
  };
  const failure = move?.failure ?? null;
  const isCancelled = failure?.code === "move_cancelled";
  useEffect(() => {
    // The host forgets the transfer first, and then its VM goes.
    if (isCancelled) void endCancelled();
    // The end of the move closes the dialog.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [isCancelled]);
  // What stops the move shows as before its start.
  const isBlockedHere = failure?.code === "move_blocked" && !failure.copy;
  useEffect(() => {
    if (!isBlockedHere) return;
    // A VM of this move is there, so the next try goes to it and makes no other one.
    if (ownVm && move) {
      setPart("computers");
      pick.select(`environment:${move.to}`);
    }
    forget();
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
    if (copiesToVm) {
      connection.cancel();
      return void endCancelled();
    }
    if (starting) {
      cancelsStart.current = true;
      return;
    }
    void cancel().then((arrived) => {
      if (!arrived) setCancelling(false);
    });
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
  useKeepsFocus(dialogRef);

  const act = (action: BlockerAction, { runId }: MoveBlocker) => {
    if (action !== "pause")
      kept = {
        project: projectId,
        part,
        row: pick.row?.key ?? null,
        provider: vm.need.selected,
      };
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

  const [wasBlocked, setWasBlocked] = useState(false);
  if (isBlocked && !wasBlocked) setWasBlocked(true);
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
        ? `${placeTitle(destination)} has another copy of ${projectName}`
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
        {/* MPU-FR-NHSG: the blockers say how many are left, and this says the end. */}
        <span className="sr-only" role="status">
          {wasBlocked && !isBlocked && shown === "choose" ? "Nothing stops the move now." : ""}
        </span>
        {ownVm && !isRunning && (
          <OwnVmBox
            vm={ownVm}
            error={vmError}
            onDeleted={() => {
              setOwnVm(null);
              setVmError("");
              setView({ kind: "choose" });
              setPart("computers");
              forget();
            }}
          />
        )}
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
            onRetry={() => (openFailure ? void open() : move && void go(move.to))}
            onNewFolder={() => move && void go(move.to, true)}
            onClose={onClose}
            onBack={() => {
              if (openFailure) return onClose();
              // The VM is a usual environment from now, and its row is in the list.
              if (ownVm && move) pick.select(`environment:${move.to}`);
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
              {hasList && isSettled && (
                <>
                  <PartChoice part={part} onChange={setPart} />
                  {creation.failure && part === "vm" && (
                    <p className="env-note env-note--error" role="alert">
                      {creation.failure.message}
                    </p>
                  )}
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
                disabled={!check || isBlocked || !isSettled || !(part === "vm" ? chosenVm : pick.choice)}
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
