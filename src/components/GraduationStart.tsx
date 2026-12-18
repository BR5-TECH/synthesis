/**
 * The dialog a graduation starts from
 * (`../../specifications/ui/GSD-graduation-start-dialog.md`).
 *
 * It opens from a draft's own **Graduate** action, from the **Graduate…** entry
 * of a GitHub-shadow row in the Drafts panel, and from the Ready tasks section
 * of the Git panel, and from nowhere else (GSD-FR-QMTF). A GitHub-shadow draft
 * gets the same dialog with the same questions (GSD-FR-LXAF). It asks where the
 * run works (GSD-FR-BZHW): an existing work stream, a stream it creates, or the
 * worktree that is active when the author confirms. For a stream run that will
 * wait, it also asks what the run does with work standing uncommitted there
 * when its turn comes and under what message (GSD-FR-VKLD, GSD-FR-WQPD,
 * GSD-FR-MZTB). A stream run waits when the chosen stream is occupied, or when
 * the project-wide limit of graduation runs is full. A new stream is free, so
 * it asks only where the limit is full (GSD-FR-QGTC). The dialog reads the
 * capacity when it opens and on every queue change (GSD-FR-LHQY). It states
 * each reason for a wait (GSD-FR-KDBU), and it states a capacity it cannot read
 * and then treats the limit as not full (GSD-FR-NOID). Work directly asks
 * nothing. Every answer travels with the run, so a run that waits behind
 * another one asks the author nothing when it starts.
 */

import { isImeComposing } from "../imeComposition";
import { useCallback, useEffect, useRef, useState } from "react";

import * as api from "../api";
import { onWorktreeContextChanged } from "../events";
import { logError, logInfo, logWarn } from "../logging";
import {
  DEFAULT_STANDING_WORK,
  defaultCommitMessage,
  graduationErrorMessage,
  splitTyped,
} from "../state/graduation";
import type {
  DirectGraduationPreflight,
  GraduationRun,
  OpenSpecFailure,
  StandingWork,
  WorkStreamSummary,
} from "../types";
import {
  isOccupied,
  isProjectLimitFull,
  standingWorkCommits,
} from "../state/graduation";
import { Icon } from "./icons";
import { StandingWorkChoice } from "./StandingWorkChoice";
import { CapacityUnread, SlotWait, useGraduationCapacity } from "./GraduationStart/capacity";
import {
  DestinationChoice,
  type Destination,
  type DestinationInput,
} from "./GraduationStart/destination";
import { DirectChoice, directBlocker } from "./GraduationStart/direct";
import { StageAgentLines } from "./GraduationStart/stageAgents";
import { parseBackendStartRefusal, type BackendStartRefusal } from "./protocolBackendText";
import { BRANCHES_FAILED_ID, NewStreamFields } from "./GraduationStart/newStream";
import {
  CHANGE_NAME_REFUSALS,
  ChangeNameField,
  DIRECT_PROPOSE_REASON,
  GraduateAsChoice,
  changeNameRefusalText,
  useOpenspecMode,
  type GraduateAs,
} from "./GraduationStart/proposeChange";
import { deriveChangeName, isValidChangeName } from "../state/openspec/changeName";
import { useGraduationQueueRuns } from "./GraduationStart/queue";
import { refusalText, splitRefusal } from "./WorkStreamSelector/refusals";
import { reportDockerSocketRefusal } from "../state/dockerSocketRefusal";
import { useInlineWriteGuard } from "./MainBranchWrite";
import { parseMainBranchRefusal } from "../state/mainBranchWrite";
import { noticeFailureOf, refusalString } from "../state/openspec/failureNotice";
import { OpenSpecFailureNotice } from "./OpenSpecFailureNotice";

/** The refusals of a direct start that the preflight must be read again for. */
const DIRECT_REFUSALS = [
  "worktree_identity_changed",
  "direct_branch_changed",
  "direct_worktree_detached",
  "direct_worktree_dirty",
];

export interface GraduationStartProps {
  draftId: string;
  draftName: string;
  onClose: () => void;
  onStarted: (run: GraduationRun) => void;
}

export function GraduationStart({
  draftId,
  draftName,
  onClose,
  onStarted,
}: GraduationStartProps) {
  const [streams, setStreams] = useState<WorkStreamSummary[] | null>(null);
  const [streamId, setStreamId] = useState<string>("");
  /** GSD-FR-BZHW: where the run works. */
  const [destination, setDestination] = useState<Destination>("stream");
  /** GSD-FR-QGTC: the fields of New stream. */
  const [newName, setNewName] = useState("");
  const [newBranch, setNewBranch] = useState("");
  /** GSD-FR-YCOM: the branches a new stream may be created from could not be read. */
  const [branchesFailed, setBranchesFailed] = useState(false);
  const [branches, setBranches] = useState<string[]>([]);
  const [nameError, setNameError] = useState<string | null>(null);
  /** GSD-FR-FQQP: what the active worktree says, read when Work directly is chosen. */
  const [preflight, setPreflight] = useState<DirectGraduationPreflight | null>(null);
  const [preflightError, setPreflightError] = useState<string | null>(null);
  const nameRef = useRef<HTMLInputElement>(null);
  // GSD-FR-WMTD: the name field takes focus when the dialog opens on a choice
  // that asks it and when such a choice is clicked, but not while the arrow
  // keys walk the destination toggle, which would take focus out of it.
  const nameTakesFocus = useRef(true);
  const [standingWork, setStandingWork] =
    useState<StandingWork>(DEFAULT_STANDING_WORK);
  const [message, setMessage] = useState("");
  /** GSD-FR-HVDN: the runs the default of the message is read from. */
  const queueRuns = useGraduationQueueRuns(draftId);
  /** The stream the message was last defaulted for, and whether the author typed since. */
  const defaultedFor = useRef<string | null>(null);
  const messageEdited = useRef(false);
  const [busy, setBusy] = useState(false);
  // GSD-FR-RFIG: a refusal in words, or an OpenSpec failure for its notice.
  const [error, setError] = useState<string | OpenSpecFailure | null>(null);
  /** GSD-FR-RMIL: a protocol backend refusal, under the line of its stage. */
  const [backendRefusal, setBackendRefusal] = useState<BackendStartRefusal | null>(null);
  /** GSD-FR-QGTC: both New stream and Temporary stream make a stream here. */
  const makesStream = destination === "new" || destination === "temporary";
  /** GSD-FR-CXVA: whether the streams listing itself could not be read. */
  const [unreadable, setUnreadable] = useState(false);
  const pickerRef = useRef<HTMLSelectElement>(null);
  const closeRef = useRef<HTMLButtonElement>(null);
  /** GSD-FR-WMTD, GSD-FR-DCLQ: the selected Graduate as segment. */
  const graduateAsRef = useRef<HTMLButtonElement | null>(null);
  /** GSD-FR-LHQY: the project-wide limit of graduation runs. */
  const capacityRead = useGraduationCapacity(draftId);
  const errorRef = useRef<HTMLParagraphElement & HTMLDivElement>(null);
  /** GSD-FR-DCLQ: whether OpenSpec mode is active, read when the dialog opens. */
  const openspecMode = useOpenspecMode(draftId);
  const [graduateAs, setGraduateAs] = useState<GraduateAs>("propose");
  /** GSD-FR-CKSV: the change name, prefilled from the draft. */
  const [changeName, setChangeName] = useState(() => deriveChangeName(draftName, draftId));
  /** GSD-FR-DCBH: a refusal of the change name, against the field. */
  const [changeError, setChangeError] = useState<string | null>(null);
  /** GSD-FR-DCLQ: a propose run is made only while the mode is active. */
  const proposing = openspecMode.active && graduateAs === "propose";

  // GSD-FR-WMTD / SNV-FR-56: it is the one overlay while it stands, and Escape
  // dismisses it — from the keyboard, wherever focus is, on the terms every
  // other window of the shell sets.
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !isImeComposing(event) && !busy) onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose, busy]);

  // GSD-FR-WMTD: the first thing the dialog asks takes focus as soon as there
  // is something to choose, so it is answerable without a pointer. A dialog
  // with nothing to answer — no stream, or a listing that could not be read —
  // puts the keyboard on its own close control instead, because focus left
  // outside an overlay reaches the surface underneath it.
  //
  // GSD-FR-DCLQ: while OpenSpec mode is active, **Graduate as** is the first
  // thing the dialog asks, so its selected segment takes focus. The dialog
  // waits for the mode read too, so focus does not jump after it arrives.
  useEffect(() => {
    if (streams === null || !openspecMode.settled) return;
    const first = openspecMode.active ? graduateAsRef.current : null;
    (first ?? pickerRef.current ?? closeRef.current)?.focus();
  }, [streams, openspecMode.settled, openspecMode.active]);

  // GSD-FR-JYRP: a refusal renders at the foot of a body that scrolls, so it
  // is brought into view. A refusal the author cannot see reads as a Graduate
  // control that did nothing.
  useEffect(() => {
    if (error) errorRef.current?.scrollIntoView?.({ block: "nearest" });
  }, [error]);

  useEffect(() => {
    let live = true;
    api
      .listWorkStreams()
      .then((found) => {
        if (!live) return;
        // GSD-FR-ZPWN / WSS-FR-OQYG: a stream the backend reports missing has
        // no working copy to run in, so it is not one this window offers.
        const usable = found.filter(({ stream }) => !stream.isMissing);
        setStreams(usable);
        setStreamId(usable[0]?.stream.id ?? "");
        // GSD-FR-BZHW / GSD-FR-LDGM: the dialog rests on an existing stream
        // where the project holds one, and on New stream where it holds none.
        setDestination(usable.length > 0 ? "stream" : "new");
      })
      .catch((reason) => {
        if (!live) return;
        setStreams([]);
        setUnreadable(true);
        setDestination("new");
        // The typed code alone: a refusal's detail carries project paths, and
        // nothing downstream redacts what reaches the Logs panel.
        const [code] = splitTyped(String(reason));
        logError(["frontend"], "the project's work streams could not be read", {
          draftId,
          code,
        });
        setError(graduationErrorMessage(String(reason)));
      });
    return () => {
      live = false;
    };
  }, []);

  /**
   * GSD-FR-FQQP / GSD-FR-YBLC: read the active worktree. Held on the draft's id
   * alone so a read made on an event does not restart the dialog.
   */
  const readPreflight = useCallback(async () => {
    try {
      const found = await api.preflightDirectGraduation();
      setPreflight(found);
      setPreflightError(null);
    } catch (reason) {
      const [code] = splitTyped(String(reason));
      logError(["frontend"], "the active worktree could not be read for a direct start", {
        draftId,
        code,
      });
      setPreflight(null);
      setPreflightError(graduationErrorMessage(String(reason)));
    }
  }, [draftId]);

  // GSD-FR-FQQP: the preflight is read when Work directly is chosen, and again
  // whenever the worktree or its branch changes under the open dialog.
  useEffect(() => {
    if (destination !== "direct") return;
    void readPreflight();
    let unlisten: (() => void) | null = null;
    let live = true;
    void onWorktreeContextChanged(() => void readPreflight()).then((fn) => {
      if (live) unlisten = fn;
      else fn();
    });
    return () => {
      live = false;
      unlisten?.();
    };
  }, [destination, readPreflight]);

  // GSD-FR-QGTC: the branches a new stream may be created from, read when New
  // stream is chosen. The branch checked out in the active worktree rests first.
  useEffect(() => {
    if (!makesStream) return;
    if (nameTakesFocus.current) nameRef.current?.focus();
    let live = true;
    api
      .listWorktreesAndBranches()
      .then((listing) => {
        if (!live) return;
        const active = listing.worktrees.find((entry) => entry.isActive);
        const names = [
          active?.branch,
          ...listing.worktrees
            .filter((entry) => !entry.stream && !entry.isDetached)
            .map((entry) => entry.branch),
          ...listing.branches.map((entry) => entry.name),
        ].filter((name): name is string => Boolean(name));
        const unique = Array.from(new Set(names));
        setBranches(unique);
        setBranchesFailed(false);
        setNewBranch((held) => held || unique[0] || "");
      })
      .catch((reason: unknown) => {
        // GSD-FR-YCOM: the failure is said under Created from, and a new
        // stream cannot start while no base branch is known.
        logWarn(["frontend"], "branches for a new stream could not be read", {
          reason: String(reason),
        });
        if (!live) return;
        setBranches([]);
        setBranchesFailed(true);
      });
    return () => {
      live = false;
    };
  }, [makesStream]);

  // GSD-FR-HVDN: the message of the first selected stream is prefilled once
  // the runs are read, unless the author typed before they arrived. New stream
  // has no such default, so nothing is prefilled while it is the destination.
  useEffect(() => {
    if (destination !== "stream") return;
    if (!queueRuns || !streamId || defaultedFor.current === streamId) return;
    defaultedFor.current = streamId;
    if (!messageEdited.current) setMessage(defaultCommitMessage(queueRuns, streamId));
  }, [queueRuns, streamId, destination]);

  /**
   * GSD-FR-HVDN: another existing stream replaces the message with its default,
   * also where the author edited the previous value.
   */
  const editMessage = (value: string) => {
    messageEdited.current = true;
    setMessage(value);
  };

  const selectStream = (nextId: string) => {
    setStreamId(nextId);
    messageEdited.current = false;
    defaultedFor.current = queueRuns ? nextId : null;
    setMessage(queueRuns ? defaultCommitMessage(queueRuns, nextId) : "");
  };

  /**
   * GSD-FR-HVDN: New stream starts with an empty field, so the message the
   * other destination held is cleared. A return to Existing stream applies the
   * selected stream's default again.
   */
  const selectDestination = (value: Destination, via: DestinationInput) => {
    setError(null);
    nameTakesFocus.current = via === "click";
    const makes = value === "new" || value === "temporary";
    if (makes && !makesStream) {
      messageEdited.current = false;
      defaultedFor.current = null;
      setMessage("");
    } else if (value === "stream" && makesStream) {
      selectStream(streamId);
    }
    setDestination(value);
  };

  /** GSD-FR-TZGT: re-read the listing, keeping a stream the dialog created. */
  const adoptStream = async (createdId: string) => {
    try {
      const found = await api.listWorkStreams();
      const usable = found.filter(({ stream }) => !stream.isMissing);
      setStreams(usable);
    } catch {
      // The listing is a convenience here; the stream exists either way.
    }
    // GSD-FR-HVDN: a stream the dialog created is no other selection, so the
    // message stays as the author left it.
    defaultedFor.current = createdId;
    setStreamId(createdId);
    setDestination("stream");
    setNewName("");
  };

  /** GSD-FR-DCLQ: what the run makes. A refusal of the other choice is cleared. */
  const selectGraduateAs = (value: GraduateAs) => {
    setError(null);
    setChangeError(null);
    setGraduateAs(value);
  };

  // GSD-FR-AGPL: a status that arrives after Work directly was chosen moves a
  // propose run to a stream destination too.
  useEffect(() => {
    if (proposing && destination === "direct" && streams !== null) {
      selectDestination(streams.length > 0 ? "stream" : "new", "arrows");
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [proposing, destination, streams]);

  const startRef = useRef<() => Promise<void>>(async () => {});
  const startInFlight = useRef(false);
  const start = async () => {
    // GSD-FR-BFOU: one start at a time. The ref sees a start that the
    // render has not shown yet.
    if (busy || startInFlight.current) return;
    if (destination === "stream" && !streamId) return;
    // GSD-FR-WJHN: a temporary stream takes the draft's name where none is typed.
    if (destination === "new" && !newName.trim()) return;
    if (
      destination === "direct" &&
      (!preflight || directBlocker(preflight, temporaryStreamIds))
    ) {
      return;
    }
    // GSD-FR-DCBH / GSD-FR-AGPL: a propose start needs a valid name and a stream.
    if (proposing && (!isValidChangeName(changeName) || destination === "direct")) return;
    // GSD-FR-ZAFX: the change name of a propose run, and null for every other run.
    const openspecChange = proposing ? changeName : null;
    startInFlight.current = true;
    setBusy(true);
    setError(null);
    setBackendRefusal(null);
    setNameError(null);
    setChangeError(null);
    let createdStream: string | null = null;
    try {
      let run: GraduationRun;
      if (destination === "direct" && preflight) {
        // GSD-FR-USOH: the start is bound to the worktree and branch the
        // author was shown; the backend refuses where either has moved.
        run = await api.startDirectGraduation(
          draftId,
          preflight.worktreePath,
          preflight.branch ?? "",
        );
      } else if (makesStream) {
        // GSD-FR-QGTC: the stream is made first, free, and the run starts on it.
        // GSD-FR-XNPD: a temporary stream is made with the flag set.
        try {
          const created = await api.createWorkStream(
            newName.trim() || (destination === "temporary" ? draftName : ""),
            newBranch || undefined,
            destination === "temporary",
          );
          createdStream = created.id;
        } catch (reason) {
          // A name refusal renders against the name field; the dialog stays.
          const [code] = splitRefusal(String(reason));
          logError(["frontend"], "a work stream could not be created for a graduation", {
            draftId,
            code,
          });
          setNameError(refusalText(String(reason)));
          return;
        }
        // GSD-FR-QGTC: the choice travels only where the limit made it ask.
        run = await api.startGraduation(
          draftId,
          createdStream,
          newWaits ? standingWork : DEFAULT_STANDING_WORK,
          newWaits && standingWorkCommits(standingWork)
            ? message.trim() || null
            : null,
          openspecChange,
        );
      } else {
        run = await api.startGraduation(
          draftId,
          streamId,
          streamWaits ? standingWork : DEFAULT_STANDING_WORK,
          // GSD-FR-MZTB: the message belongs to a commit, so a choice that makes
          // none carries none — whatever the author typed before they chose it.
          streamWaits && standingWorkCommits(standingWork)
            ? message.trim() || null
            : null,
          openspecChange,
        );
      }
      onStarted(run);
    } catch (reason) {
      // GSD-FR-JYRP: the refusal is rendered here, every answer is left as the
      // author set it, and nothing about the draft changed.
      // MBW-FR-YSMC: a refusal of the main branch write check shows the
      // section with the guard it carries, and a confirm starts once more.
      if (parseMainBranchRefusal(reason)) {
        // GSD-FR-TZGT: a stream the dialog made is kept, so the retry uses it.
        if (createdStream) await adoptStream(createdStream);
        writeGuard.adoptRefusal(reason, () => void startRef.current());
        return;
      }
      const text = refusalString(reason);
      const [code, detail] = splitTyped(text);
      // GSD-FR-RFIG: an OpenSpec failure renders its notice.
      const failure = noticeFailureOf(reason);
      // GSD-FR-DCBH: a refusal of the change name renders against the field.
      // GSD-FR-RMIL: a protocol backend refusal renders under its stage line.
      const backend = parseBackendStartRefusal(text);
      if (CHANGE_NAME_REFUSALS.includes(code)) setChangeError(changeNameRefusalText(code));
      else if (backend) setBackendRefusal(backend);
      else setError(failure ?? graduationErrorMessage(text));
      logError(["frontend"], "graduation could not be started", { draftId, code });
      // GSD-FR-BXKR: a missing Docker socket is also raised as an Error toast,
      // addressed to the place where the path is corrected.
      if (code === "docker_socket_unavailable") reportDockerSocketRefusal(detail);
      if (createdStream) {
        // GSD-FR-TZGT: the stream the dialog made stays, and a retry starts on
        // it instead of making a second.
        logInfo(["frontend"], "a refused start kept the work stream the dialog created", {
          draftId,
        });
        await adoptStream(createdStream);
      }
      // GSD-FR-YBLC: a refusal that names the worktree is read again.
      if (destination === "direct" && DIRECT_REFUSALS.includes(code)) {
        await readPreflight();
      }
    } finally {
      startInFlight.current = false;
      setBusy(false);
    }
  };

  startRef.current = start;

  const chosen = streams?.find((s) => s.stream.id === streamId);
  // GSD-FR-WQPD: a stream that dispatches at once makes the question one the
  // author can answer by looking, so it is not asked. What the run carries
  // then is the resting position and no message of its own.
  const occupied = isOccupied(chosen);
  // GSD-FR-LHQY / GSD-FR-NOID: a limit that is full, or a capacity not read.
  const capacity = capacityRead.status === "read" ? capacityRead.capacity : null;
  const limitFull = isProjectLimitFull(capacity);
  const fullLimit = typeof capacity?.limit === "number" ? capacity.limit : null;
  // GSD-FR-WQPD: a stream run waits when its stream is occupied or the limit is
  // full. A new stream is free, so only the limit makes it wait (GSD-FR-QGTC).
  const streamWaits = occupied || limitFull;
  const newWaits = limitFull;
  /** GSD-FR-RLFC: the temporary streams, which take no direct run. */
  const temporaryStreamIds = new Set(
    (streams ?? []).filter((s) => s.stream.temporary).map((s) => s.stream.id),
  );
  // GSD-FR-YSMC: every start commits draft storage on the active worktree's
  // branch, so its guard is read when the dialog opens.
  const writeGuard = useInlineWriteGuard({
    write: destination === "direct" ? "start_direct_run" : "start_graduation",
    onCancel: onClose,
  });
  const canStart =
    !busy &&
    !writeGuard.blocked &&
    // GSD-FR-DCLQ: the dialog knows what it starts once the status read settles.
    openspecMode.settled &&
    (!proposing || (isValidChangeName(changeName) && destination !== "direct")) &&
    (destination === "stream"
      ? Boolean(streamId)
      : destination === "new"
        ? newName.trim() !== "" && newBranch !== ""
        : destination === "temporary"
          ? newBranch !== ""
          : Boolean(preflight) && !directBlocker(preflight, temporaryStreamIds));

  return (
    <div
      className="scrim"
      role="presentation"
      onClick={(event) => {
        // GSD-FR-WMTD: a click on the backdrop cancels, as it does on every
        // other window of the shell.
        if (event.target === event.currentTarget && !busy) onClose();
      }}
    >
      <div
        className="modal graduation-start"
        role="dialog"
        aria-modal="true"
        aria-labelledby="graduation-start-title"
        aria-describedby="graduation-start-what"
        data-testid="graduation-start"
      >
        <div className="modal__head">
          <Icon.Graduate size={14} />
          <h2 className="modal__title" id="graduation-start-title">
            Implement “{draftName}”
          </h2>
          <button
            type="button"
            className="btn btn--ghost btn--icon btn--sm"
            ref={closeRef}
            aria-label="Close"
            disabled={busy}
            onClick={onClose}
          >
            <Icon.X size={12} />
          </button>
        </div>

        <div className="modal__body">
          <p className="t-ui-sm graduation-start__what" id="graduation-start-what">
            An agent does the work this prompt asks for, in a work stream, and
            commits it there when a review lets it through.
          </p>

          {/* GSD-FR-YDJG / GSD-FR-RMIL: the agent of each stage. */}
          <StageAgentLines refusal={backendRefusal} />

          {streams === null && (
            <p className="t-ui-sm">Reading the project's work streams…</p>
          )}

          {/* GSD-FR-CXVA: the read failed, so what the project holds is
              unknown. Saying it has no stream would be a statement this window
              cannot make. */}
          {unreadable && (
            <p
              className="graduation-start__notice"
              data-testid="graduation-start-unreadable"
            >
              The project's work streams could not be read, so there is no
              existing stream to choose. What went wrong is below.
            </p>
          )}

          {/* GSD-FR-LDGM: a project with no stream has none to choose, and the
              dialog says where else the run can work. */}
          {streams !== null && streams.length === 0 && !unreadable && (
            <p
              className="graduation-start__notice"
              data-testid="graduation-start-no-streams"
            >
              This project has no work stream yet. Create one here, or work
              directly in the active worktree.
            </p>
          )}

          {/* GSD-FR-DCLQ / GSD-FR-CKSV: what the run makes, while OpenSpec
              mode is active, and the name of the change it proposes. */}
          {openspecMode.active && (
            <GraduateAsChoice
              value={graduateAs}
              disabled={busy}
              onChange={selectGraduateAs}
              selectedRef={graduateAsRef}
            />
          )}
          {proposing && (
            <ChangeNameField
              value={changeName}
              onChange={(value) => {
                setChangeName(value);
                setChangeError(null);
              }}
              refusal={changeError}
              disabled={busy}
            />
          )}

          {streams !== null && (
            <DestinationChoice
              value={destination}
              disabled={busy}
              noStream={streams.length === 0}
              directDisabledReason={proposing ? DIRECT_PROPOSE_REASON : null}
              onChange={selectDestination}
            />
          )}

          {streams !== null && destination === "stream" && streams.length > 0 && (
            <>
              <div className="picker-field">
                <label
                  className="picker-field__label"
                  htmlFor="graduation-stream"
                >
                  Work stream
                </label>
                <select
                  id="graduation-stream"
                  className="select"
                  ref={pickerRef}
                  value={streamId}
                  disabled={busy}
                  onChange={(event) => selectStream(event.target.value)}
                >
                  {streams.map(({ stream, queuedRunCount }) => (
                    <option key={stream.id} value={stream.id}>
                      {stream.name}
                      {stream.temporary ? " · temporary" : ""}
                      {queuedRunCount > 0 ? ` · ${queuedRunCount} queued` : ""}
                    </option>
                  ))}
                </select>
                {/* GSD-FR-HRJE: a busy stream is offered like every other one,
                    and what choosing it means for when the run starts stands
                    with the control it is about. */}
                {chosen?.stream.busyRunId && (
                  <p
                    className="t-ui-xs graduation-start__note"
                    data-testid="graduation-start-busy"
                  >
                    A run holds “{chosen.stream.name}” now, working or at rest.
                    This one waits behind it until that run is completed or
                    discarded.
                  </p>
                )}
                {/* GSD-FR-LHQY / GSD-FR-KDBU: the limit is a reason of its own,
                    stated beside the busy note when both apply. */}
                {limitFull && fullLimit !== null && chosen && (
                  <SlotWait
                    limit={fullLimit}
                    target={{
                      kind: "stream",
                      name: chosen.stream.name,
                      occupied,
                    }}
                  />
                )}
              </div>

              {streamWaits && (
                <StandingWorkChoice
                  name="graduation-start"
                  value={standingWork}
                  disabled={busy}
                  onChange={setStandingWork}
                  message={message}
                  onMessage={editMessage}
                  messageDefault={draftName}
                />
              )}
            </>
          )}

          {/* GSD-FR-NOID: a capacity that is not read is stated, for the two
              destinations that a project slot can make wait. */}
          {streams !== null &&
            destination !== "direct" &&
            capacityRead.status === "unread" && (
              <CapacityUnread reason={capacityRead.reason} />
            )}

          {/* GSD-FR-QGTC: a stream made here is free, so it asks the
              standing-work choice only where the limit is full. */}
          {streams !== null && makesStream && (
            <NewStreamFields
              temporary={
                destination === "temporary" ? { placeholder: draftName } : null
              }
              name={newName}
              onName={(value) => {
                setNewName(value);
                setNameError(null);
              }}
              branch={newBranch}
              onBranch={setNewBranch}
              branches={branches}
              branchesFailed={branchesFailed}
              nameError={nameError}
              disabled={busy}
              nameRef={nameRef}
            />
          )}

          {streams !== null && makesStream && newWaits && fullLimit !== null && (
            <>
              <SlotWait limit={fullLimit} target={{ kind: "new" }} />
              <StandingWorkChoice
                name="graduation-start"
                value={standingWork}
                disabled={busy}
                onChange={setStandingWork}
                message={message}
                onMessage={editMessage}
                messageDefault={draftName}
              />
            </>
          )}

          {/* GSD-FR-FQQP: the worktree the run will write in. It asks no
              standing-work choice and no commit message. */}
          {streams !== null && destination === "direct" && (
            <DirectChoice
              preflight={preflight}
              unreadable={preflightError}
              temporaryStreamIds={temporaryStreamIds}
            />
          )}

          {typeof error === "string" && (
            <p
              className="graduation-start__notice graduation-start__notice--refused"
              role="alert"
              ref={errorRef}
              data-testid="graduation-start-error"
            >
              {error}
            </p>
          )}
          {/* GSD-FR-RFIG: an OpenSpec refusal in its notice, with its
              actions, and that no run started. */}
          {error !== null && typeof error !== "string" && (
            <div
              className="graduation-start__notice graduation-start__notice--refused"
              ref={errorRef}
              data-testid="graduation-start-error"
            >
              <OpenSpecFailureNotice
                failure={error}
                surface="graduation_start_propose"
                change={proposing ? changeName : null}
                frame="No run started."
              />
            </div>
          )}
        </div>

        {writeGuard.section}
        <div className="modal__actions">
          <button
            type="button"
            className="btn btn--ghost"
            disabled={busy}
            onClick={onClose}
          >
            Cancel
          </button>
          <button
            type="button"
            className="btn btn--primary"
            onClick={start}
            // While a start is in flight the button is disabled but keeps its
            // focus stop, so the focus stays in the dialog.
            disabled={!canStart && !busy}
            aria-disabled={busy ? "true" : undefined}
            aria-describedby={
              // GSD-FR-YCOM: the reason a new stream cannot start.
              [writeGuard.describedBy, makesStream && branchesFailed ? BRANCHES_FAILED_ID : undefined]
                .filter(Boolean)
                .join(" ") || undefined
            }
            data-testid="graduation-start-confirm"
          >
            {busy
              ? "Starting…"
              : proposing
                ? "Propose OpenSpec change"
                : destination === "new"
                ? "Create stream and implement"
                : destination === "temporary"
                  ? "Create temporary stream and implement"
                  : destination === "direct"
                  ? "Implement here"
                  : "Implement"}
          </button>
        </div>
      </div>
    </div>
  );
}
