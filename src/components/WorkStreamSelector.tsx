/**
 * The top-chrome work-stream selector
 * (`../../specifications/ui/WSS-work-stream-selector.md`).
 *
 * A **work stream** is a named branch and working copy the application owns and
 * that lives longer than one graduation run. Runs execute in it and commit onto
 * it, so this control answers "which streams does this project hold, what is in
 * each, and which agent is busy in one?" — and it is where a stream is made,
 * merged back into the branch it came from, and removed. A merge Git settles
 * completes here at once. A merge Git cannot settle becomes a merge run, which
 * this surface shows the status of and opens in Runs (WSS-FR-OFCU,
 * WSS-FR-AWRS).
 *
 * It sits immediately after the worktree selector (WSS-FR-JVUF) because a
 * stream is a checkout of the same repository, and the author moves between the
 * two the same way.
 *
 * The component performs no Git operation and computes nothing about the
 * repository: it renders what `"list work streams"` reports, and every
 * `"work streams changed"` event reloads that listing rather than the surface
 * patching what it thinks its own act did (WSS-FR-JBYF).
 */

import { useCallback, useEffect, useRef, useState } from "react";

import * as api from "../api";
import { runMainBranchWrite, WRITE_CANCELLED } from "../state/mainBranchWrite";
import { onWorkStreamUpdateProgress, onWorkStreamsChanged } from "../events";
import { logError, logInfo, logWarn } from "../logging";
import { errorLogCode } from "../errorLogCode";
import type {
  StreamMergePublication,
  StreamMergeResult,
  StreamUpdateStrategy,
  WorkStreamSummary,
} from "../types";
import { STREAM_ERRORS } from "../types";
import { temporaryMergeMessage } from "../state/graduation";
import { Icon } from "./icons";

export interface WorkStreamSelectorProps {
  /**
   * Whether the open project's content root sits inside a Git repository.
   * Nothing renders at all when it does not (WSS-FR-JVUF).
   */
  inRepository: boolean;
  /** The branch the active worktree stands on, which pre-fills the dialog. */
  activeBranch?: string | null;
  /**
   * WSS-FR-XZRD / SNV-FR-56: called when this dropdown opens, so every other
   * floating overlay of the main window closes rather than coexisting with it.
   */
  onOpen?: () => void;
  /**
   * WSS-FR-YCAL: open a stream's working copy as the project's content root.
   * The caller owns the switch itself — flush, close every tab, invoke — so the
   * ordering has one implementation (per `WTS-worktree-selector.md` WTS-FR-22).
   */
  onActivate: (path: string) => Promise<{ ok: true } | { ok: false; error?: string }>;
  /**
   * WSS-FR-TQBN / CMW-FR-KRVP: the author chose to commit the merge, so the
   * commit-message window opens with this stream. The shell owns that window,
   * which answers with **the message alone** and closes at once; the merge is
   * this surface's to start, to show and to report (WSS-FR-HGWL). The default
   * message of a temporary stream travels with the request (WSS-FR-GQXN).
   */
  onRequestMergeCommit: (
    streamId: string,
    streamName: string,
    defaultMessage?: string,
  ) => Promise<string | null>;
  /** WSS-FR-OMAP: route to the Changes panel, where uncommitted work is settled. */
  onOpenChanges?: () => void;
  /**
   * WSS-FR-AWRS: open the bottom panel on the Runs surface with its graduation
   * section active and this run selected — the result a `run` address has
   * (per `NTF-notifications.md` NTF-FR-17). The shell owns the navigation.
   */
  onOpenRun: (runId: string) => void;
  /**
   * WSS-FR-KHGP: open the Create a PR window (per
   * `CPR-create-pull-request.md` CPR-FR-FDVO) for a stream. The shell owns the
   * window; this surface starts no request and reads no repository.
   */
  onCreatePullRequest?: (source: PullRequestSource) => void;
}

import { StreamUpdateResolution, updateSubject } from "./StreamUpdateResolution";
import {
  ARCHIVE_REFUSAL_FRAME,
  refusalText,
  splitRefusal,
} from "./WorkStreamSelector/refusals";
import { noticeFailureOf, refusalString } from "../state/openspec/failureNotice";
import { reportDockerSocketRefusal } from "../state/dockerSocketRefusal";
import { NewStreamDialog } from "./WorkStreamSelector/NewStreamDialog";
import { StreamRow } from "./WorkStreamSelector/StreamRow";
import { MergePrompt } from "./WorkStreamSelector/MergePrompt";
import { RemovedNotice } from "./WorkStreamSelector/RemovedNotice";
import { useRemovedNotices } from "./WorkStreamSelector/removedNotices";
import { useMenuInWindow } from "./WorkStreamSelector/menuInWindow";
import { useTemporaryStreams } from "./WorkStreamSelector/temporary";
import type { PullRequestSource } from "./CreatePullRequest/types";
import { streamPullRequestSource } from "./WorkStreamSelector/pullRequestSource";
import { streamsChromeLabel } from "./WorkStreamSelector/chromeLabel";
import { openPullRequestFor, useOpenPullRequestList } from "../state/openPullRequests";
import type {
  MergeOutcome,
  RowError,
  RowSurface,
  RunningMerge,
  RunningUpdate,
} from "./WorkStreamSelector/rows";

export { refusalText } from "./WorkStreamSelector/refusals";
export { namedPaths } from "./WorkStreamSelector/rows";

export function WorkStreamSelector({
  inRepository,
  activeBranch,
  onOpen,
  onActivate,
  onRequestMergeCommit,
  onOpenChanges,
  onOpenRun,
  onCreatePullRequest,
}: WorkStreamSelectorProps) {
  const [open, setOpen] = useState(false);
  // WSS-FR-OBZK: the open pull requests, read when the dropdown opens.
  const openPulls = useOpenPullRequestList(open ? "open" : null, open);
  /** WSS-FR-ALEU: the stream whose branch stack is being read. */
  const [readingStack, setReadingStack] = useState<string | null>(null);
  const openRef = useRef(false);
  openRef.current = open;
  const [streams, setStreams] = useState<WorkStreamSummary[] | null>(null);
  const [surface, setSurface] = useState<RowSurface>({ kind: "none" });
  const [creating, setCreating] = useState(false);
  const [busyRow, setBusyRow] = useState<string | null>(null);
  /** WSS-FR-HGWL: the merge calls this surface is waiting on, keyed by stream. */
  const [merging, setMerging] = useState<Record<string, RunningMerge>>({});
  /**
   * WSS-FR-KMHD / WSS-FR-PLVE: what the last settled merge call of each stream
   * answered. Kept until the dropdown closes or the author starts another merge,
   * update or delete of that stream, and never read as a record.
   */
  const [outcomes, setOutcomes] = useState<Record<string, MergeOutcome>>({});
  /** WSS-FR-BDMU: the updates this surface has running, keyed by stream. */
  const [updating, setUpdating] = useState<Record<string, RunningUpdate>>({});
  /** WSS-FR-OMAP: the complete path set a dirty side was refused with. */
  const [dirtyRefusal, setDirtyRefusal] = useState<{
    streamId: string;
    paths: string[];
  } | null>(null);
  /** WSS-FR-QSAF: the same, for an update this surface started. */
  const [updateDirty, setUpdateDirty] = useState<{
    streamId: string;
    code: string;
    paths: string[];
  } | null>(null);
  /** WSS-FR-CJYE: the stale-revision refusal, in the window it was made from. */
  const [updateStale, setUpdateStale] = useState<{
    streamId: string;
    text: string;
  } | null>(null);
  /** WSS-FR-CRJD / WSS-FR-YCAL: a refusal is rendered on the row it is about. */
  const [rowError, setRowError] = useState<RowError | null>(null);
  /** WSS-FR-KDVU: the stream whose update resolution window stands open. */
  const [resolvingStream, setResolvingStream] = useState<string | null>(null);
  /** True while a call the resolution window made is still out. */
  const [resolving, setResolving] = useState(false);
  /** WSS-FR-NPXC: a refusal of a resolution action, in the window it was made from. */
  const [resolveError, setResolveError] = useState<string | null>(null);
  const rootRef = useRef<HTMLDivElement | null>(null);
  const triggerRef = useRef<HTMLButtonElement | null>(null);
  /** Whether this surface is still mounted, for the merges it is waiting on. */
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  /** Which listing request is the newest, so a late older answer is dropped. */
  const listingSeq = useRef(0);
  /** WSS-FR-UTJN: the newest listing failed. */
  const [listingFailed, setListingFailed] = useState(false);
  const removed = useRemovedNotices(open, streams);

  const reload = useCallback(() => {
    if (!inRepository) {
      // A later answer of a listing made while in a repository is dropped.
      listingSeq.current += 1;
      setStreams(null);
      setListingFailed(false);
      return;
    }
    const mine = ++listingSeq.current;
    api
      .listWorkStreams()
      .then((list) => {
        // WSS-FR-GHCK: a merge run moves through many states, each of which
        // asks for a listing, so an older answer that lands late must not
        // overwrite a newer, and nothing changes after the unmount.
        if (!mounted.current || mine !== listingSeq.current) return;
        setStreams(list);
        setListingFailed(false);
      })
      .catch((reason) => {
        // WSS-FR-UTJN: the refusal code alone; its text can hold a path.
        logError(["frontend"], "work streams could not be listed", { code: errorLogCode(reason) });
        // WSS-FR-GHCK: an older failure never replaces a newer answer.
        if (!mounted.current || mine !== listingSeq.current) return;
        setStreams([]);
        setListingFailed(true);
      });
  }, [inRepository]);

  useEffect(reload, [reload]);

  /**
   * WSS-FR-PSXK: the name of the draft each busy run works on, keyed by run id.
   * A run's draft name never changes, so one read serves every later listing.
   */
  const [draftNames, setDraftNames] = useState<Record<string, string>>({});
  const draftReads = useRef<Set<string>>(new Set());
  useEffect(() => {
    for (const summary of streams ?? []) {
      const runId = summary.stream.busyRunId;
      if (!runId || draftReads.current.has(runId)) continue;
      // A merge run has no draft, and its row names the merge run instead.
      if (summary.mergeRun?.runId === runId) continue;
      draftReads.current.add(runId);
      api
        .getGraduationRun(runId)
        .then((run) => {
          const name = run?.input?.draftName ?? "";
          if (mounted.current && name) {
            setDraftNames((known) => ({ ...known, [runId]: name }));
          }
        })
        .catch((reason) => {
          // The next listing reads again, and the row names no run meanwhile.
          draftReads.current.delete(runId);
          logWarn(["frontend"], "busy run's draft name could not be read", {
            runId,
            code: errorLogCode(reason),
          });
        });
    }
  }, [streams]);

  // WSS-FR-JBYF: every event reloads the listing, whoever caused it.
  useEffect(() => {
    const pending = onWorkStreamsChanged(() => reload());
    return () => {
      void pending.then((un) => un());
    };
  }, [reload]);

  // WSS-FR-BDMU / WSS-FR-FVKO: a running update reports which turn it has
  // reached, whichever window started it. An update belongs
  // to the stream rather than to the window that asked for it, so a report for a
  // stream this surface is not already tracking starts tracking it.
  useEffect(() => {
    const pending = onWorkStreamUpdateProgress((report) => {
      if (!mounted.current || report.turn === 0) return;
      setUpdating((live) => ({
        ...live,
        [report.streamId]: {
          streamName: live[report.streamId]?.streamName ?? "",
          progress: report,
        },
      }));
    });
    return () => {
      void pending.then((un) => un());
    };
  }, []);

  /**
   * WSS-FR-TCSB: a refusal of an automatic deletion, kept per stream. It stays
   * on the row until the author starts another act on that stream, and it
   * outlives the dropdown it would have been shown in.
   */
  const [deleteRefusals, setDeleteRefusals] = useState<Record<string, string>>({});

  /**
   * WSS-FR-KFSA / WSS-FR-NZRB / WSS-FR-TCSB: delete a temporary stream after its
   * merge. The backend applies the rules of **Delete stream**, so a refusal
   * deletes nothing and is shown on the stream's row.
   */
  const deleteTemporary = useCallback(
    (summary: WorkStreamSummary, force: boolean) => {
      const { id } = summary.stream;
      logInfo(["frontend"], "a temporary stream is deleted after its merge", {
        streamId: id,
        force,
      });
      api
        .deleteWorkStream(id, force, false)
        .then(() => {
          if (mounted.current) reload();
        })
        .catch((reason) => {
          const text = String(reason instanceof Error ? reason.message : reason);
          logWarn(["frontend"], "a temporary stream could not be deleted after its merge", {
            streamId: id,
            reason: splitRefusal(text)[0] || "unknown",
          });
          if (!mounted.current) return;
          setDeleteRefusals((held) => ({ ...held, [id]: refusalText(text) }));
          reload();
        });
    },
    [reload],
  );

  /** WSS-FR-PRVK / WSS-FR-YHCT / WSS-FR-NZRB: the life of a temporary stream. */
  const temporary = useTemporaryStreams(streams, deleteTemporary);

  // WSS-FR-XZRD: a click outside closes the dropdown, and so does Escape.
  useEffect(() => {
    if (!open) return;
    const onDown = (e: MouseEvent) => {
      if (!rootRef.current?.contains(e.target as Node)) close();
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") close();
    };
    window.addEventListener("mousedown", onDown);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("mousedown", onDown);
      window.removeEventListener("keydown", onKey);
    };
  }, [open]);

  const close = () => {
    setOpen(false);
    setSurface({ kind: "none" });
    setRowError(null);
    setDirtyRefusal(null);
    setUpdateDirty(null);
    setUpdateStale(null);
    // WSS-FR-KMHD: a settled merge's answer stays until the dropdown closes.
    setOutcomes({});
    // `merging` and `updating` are deliberately kept: each outlives the dropdown
    // it was started from, and reopening must show it still running
    // (WSS-FR-HGWL, WSS-FR-BDMU).
  };

  const live = streams ?? [];
  /**
   * Put the update resolution window down, and give the keyboard back.
   *
   * The dropdown closed as the window opened (WSS-FR-KDVU), so the row that
   * opened it no longer exists to take the focus. The control that opens the
   * dropdown does, and it is where the author's next act starts.
   */
  const closeResolution = () => {
    setResolvingStream(null);
    setResolveError(null);
    rootRef.current
      ?.querySelector<HTMLElement>('[data-testid="stream-selector"]')
      ?.focus();
  };

  /**
   * WSS-FR-KDVU / WSS-FR-FVKO: the stream and update record the window is
   * about, read from the listing so the window redraws from the record on every
   * reload. A record that has gone closes the window with it.
   */
  const resolutionFor = (() => {
    if (!resolvingStream) return null;
    const summary = live.find((s) => s.stream.id === resolvingStream);
    if (!summary?.update) return null;
    return { summary, subject: updateSubject(summary.update) };
  })();
  const busyCount = live.filter((s) => s.stream.busyRunId).length;

  /** WSS-FR-DGAG / WSS-FR-UTJN: the resting label. */
  const label = streamsChromeLabel(live.length, busyCount, listingFailed);

  const menuRef = useRef<HTMLDivElement | null>(null);
  useMenuInWindow(menuRef, open, live.length + removed.notices.length);

  if (!inRepository) return null;

  /**
   * WSS-FR-HGWL: start a merge and show it while the call is out.
   *
   * The call answers once Git has settled the merge: at once for a merge Git
   * settles, and after the handoff for one it cannot (WKS-FR-QNHF). The row
   * carries the running state for the length of the call alone, and the call's
   * answer for as long as the dropdown stays open. What a conflict became — the
   * merge run — is read from the listing, never from this answer.
   */
  const startMerge = (
    summary: WorkStreamSummary,
    publication: StreamMergePublication,
  ) => {
    const id = summary.stream.id;
    // WSS-FR-XRHT: one reconciliation of a stream is startable at a time.
    // Without this a second start would replace the running call's entry and
    // then delete it when it was refused.
    if (merging[id] || updating[id]) return;
    setSurface({ kind: "none" });
    setRowError(null);
    setDirtyRefusal(null);
    setDeleteRefusals((held) => withoutKey(held, id));
    setOutcomes((held) => withoutKey(held, id));
    setMerging((live) => ({
      ...live,
      [id]: { streamName: summary.stream.name },
    }));
    logInfo(["frontend"], "work stream merge started", {
      streamId: id,
      publication: publication.kind,
    });
    // WSS-FR-DBGA / MBW-FR-YSMC: the base branch's guard, and a refusal of the
    // backend answered with the confirmation.
    runMainBranchWrite("merge_stream", () => api.mergeWorkStream(id, publication), {
      branch: summary.stream.baseBranch,
    })
      .then((result) => {
        if (!mounted.current) return;
        settleMerge(id);
        if (result === WRITE_CANCELLED) return;
        acceptMergeResult(id, result);
        if (summary.stream.temporary) {
          afterTemporaryMerge(summary, result, publication);
        }
      })
      .catch((reason) => {
        if (!mounted.current) return;
        settleMerge(id);
        // OFN-FR-CBLG: a Retry merges again with the same publication.
        reportRefusal(summary, reason, () => startMerge(summary, publication));
      });
  };

  /**
   * WSS-FR-KMHD / WSS-FR-PLVE: keep what the call answered on the row.
   *
   * A clean merge and a stream that held nothing make no run. A conflict made
   * one, and the listing the settle reloaded names it.
   */
  const acceptMergeResult = (streamId: string, result: StreamMergeResult) => {
    logInfo(["frontend"], "work stream merge answered", {
      streamId,
      kind: result.kind,
      paths:
        result.kind === "merged"
          ? result.mergedPaths.length
          : result.kind === "conflicted"
            ? result.conflictedPaths.length
            : 0,
    });
    setOutcomes((held) => ({ ...held, [streamId]: result }));
  };

  /**
   * WSS-FR-KFSA / WSS-FR-NZRB: what a merge of a temporary stream answered.
   *
   * A merge Git settled, and a stream that held nothing, delete the stream now.
   * The base branch holds no commit of the stream where the author left the
   * result uncommitted, so that deletion is forced. A conflict became a merge
   * run, and the stream is deleted when that run completes.
   */
  const afterTemporaryMerge = (
    summary: WorkStreamSummary,
    result: StreamMergeResult,
    publication: StreamMergePublication,
  ) => {
    if (result.kind === "conflicted") {
      temporary.followMergeRun(result.runId);
      return;
    }
    temporary.remove(summary, result.kind === "merged" && publication.kind === "uncommitted");
  };

  /**
   * WSS-FR-LWZB: **Yes** on the merge prompt opens the dropdown on the merge
   * confirmation of the stream. The prompt shows only while no other overlay is
   * open, so opening the dropdown closes none.
   */
  const confirmTemporaryMerge = (summary: WorkStreamSummary) => {
    temporary.answerPrompt(summary.stream.id);
    onOpen?.();
    reload();
    setRowError(null);
    setDirtyRefusal(null);
    setSurface({ kind: "merge", streamId: summary.stream.id });
    setOpen(true);
  };

  /**
   * WSS-FR-TQBN / SNV-FR-56: take the message, then start the merge.
   *
   * The dropdown closes first. The commit message window is a modal overlay of
   * the main window (per `CMW-commit-message.md` CMW-FR-01), and a dropdown
   * left open paints over its scrim — covering the window's own heading and
   * putting stream rows in front of it as click targets.
   */
  const startMergeWithMessage = (summary: WorkStreamSummary) => {
    const { id, name } = summary.stream;
    close();
    // WSS-FR-GQXN: a temporary stream proposes a message that lists its runs.
    const proposal = summary.stream.temporary
      ? defaultMergeMessage(summary)
      : Promise.resolve(undefined);
    void proposal
      .then((defaultMessage) => onRequestMergeCommit(id, name, defaultMessage))
      .then((message) => {
        // CMW-FR-09: a dismissed window starts nothing.
        if (!mounted.current || message === null) return;
        startMerge(summary, { kind: "commit", message });
      });
  };

  /**
   * WSS-FR-GQXN: the default message of a temporary stream's merge, read from
   * the project's runs when the window is asked for. A read that fails leaves
   * the message empty, and the author writes it.
   */
  const defaultMergeMessage = (
    summary: WorkStreamSummary,
  ): Promise<string | undefined> =>
    api
      .listGraduationQueue()
      .then((queue) => temporaryMergeMessage(queue.runs, summary.stream))
      .catch((reason) => {
        logWarn(["frontend"], "the runs of a temporary stream could not be read for its merge message", {
          streamId: summary.stream.id,
          reason: splitRefusal(String(reason))[0] || "unknown",
        });
        return undefined;
      });

  const settleMerge = (streamId: string) => {
    // A merge outlives the surface that started it, so an answer arriving after
    // this surface has gone reloads nothing and sets no state.
    if (!mounted.current) return;
    setMerging((live) => {
      const next = { ...live };
      delete next[streamId];
      return next;
    });
    reload();
  };

  /**
   * WSS-FR-PMYA: drive an update that stopped.
   *
   * Each of these answers with the update's own record, so the row and the
   * window both redraw from what the backend holds rather than from what this
   * surface attempted (WSS-FR-FVKO).
   */
  const driveUpdate = (
    streamId: string,
    call: () => Promise<unknown>,
    // GEA-FR-TEMG: an answer set's refusal renders inline in the question block,
    // so the window's own error line does not repeat it.
    { inlineRefusal = false }: { inlineRefusal?: boolean } = {},
  ) => {
    setResolving(true);
    setResolveError(null);
    // The promise is handed back rather than swallowed: the escalation form
    // reads it to decide whether the author's answers were accepted, and a set
    // reported as accepted when it was refused loses everything they typed
    // (per `GEA-graduation-escalation-answering.md` GEA-FR-TEMG).
    return call()
      .then(() => {
        if (mounted.current) reload();
      })
      .catch((reason) => {
        const text = String(reason instanceof Error ? reason.message : reason);
        logWarn(["frontend"], "work stream update action refused", {
          streamId,
          reason: splitRefusal(text)[0] || "unknown",
        });
        if (mounted.current && !inlineRefusal) setResolveError(refusalText(text));
        throw reason;
      })
      .finally(() => {
        if (mounted.current) setResolving(false);
      });
  };

  /** WSS-FR-NPXC: every typed refusal renders on the stream's own row. */
  const reportRefusal = (summary: WorkStreamSummary, reason: unknown, retry: () => void) => {
    const id = summary.stream.id;
    const text = reason instanceof Error ? reason.message : refusalString(reason);
    const [code, detail] = splitRefusal(text);
    logWarn(["frontend"], "work stream merge refused", {
      streamId: id,
      reason: code || "unknown",
    });
    // GSD-FR-BXKR: a merge refused for a missing Docker socket raises the same
    // Error toast a refused start does, and the row still states it.
    if (code === STREAM_ERRORS.dockerSocketUnavailable) {
      reportDockerSocketRefusal(detail);
    }
    // WSS-FR-OMAP: an uncommitted side is settled in the Changes panel, so the
    // paths are named and the author is routed there — this surface neither
    // commits nor discards their work.
    if (code === STREAM_ERRORS.dirty || code === STREAM_ERRORS.baseDirty) {
      setSurface({ kind: "merge", streamId: id });
      setDirtyRefusal({ streamId: id, paths: detail ? detail.split(", ") : [] });
      setOpen(true);
      return;
    }
    // GRB-FR-MWTC: a cancellation reads as what the author did rather than as a
    // failure they did not cause; `refusalText` carries that wording with every
    // other typed refusal. WSS-FR-NTGC: an OpenSpec failure of the archive
    // step renders its notice.
    const failure = noticeFailureOf(reason);
    setRowError(
      failure
        ? { id, text: ARCHIVE_REFUSAL_FRAME, failure: { failure, retry } }
        : { id, text: refusalText(text) },
    );
  };

  /**
   * WSS-FR-WPGR: start an update with the revision the window displayed.
   *
   * The call is not awaited by anything the author is looking at: an update may
   * spend three semantic turns, so the window closes at once and the row
   * carries the state from here on.
   */
  const startUpdate = (
    summary: WorkStreamSummary,
    strategy: StreamUpdateStrategy,
  ) => {
    const id = summary.stream.id;
    // WSS-FR-XRHT: one reconciliation of a stream is startable at a time.
    if (updating[id] || merging[id]) return;
    setSurface({ kind: "none" });
    setRowError(null);
    setOutcomes((held) => withoutKey(held, id));
    setUpdateDirty(null);
    setUpdateStale(null);
    setUpdating((live) => ({
      ...live,
      [id]: { streamName: summary.stream.name, progress: null },
    }));
    logInfo(["frontend"], "work stream update started", {
      streamId: id,
      strategy,
    });
    // WKS-FR-MJEB: the call answers at once with the update's record. What the
    // update settles reaches this surface through `"work streams changed"`.
    api
      .updateWorkStream(id, strategy, summary.baseTipRevision)
      .then(() => {
        if (!mounted.current) return;
        settleUpdate(id);
      })
      .catch((reason) => {
        if (!mounted.current) return;
        settleUpdate(id);
        reportUpdateRefusal(summary, reason);
      });
  };

  const settleUpdate = (streamId: string) => {
    if (!mounted.current) return;
    setUpdating((live) => {
      const next = { ...live };
      delete next[streamId];
      return next;
    });
    reload();
  };

  /** WSS-FR-ZWCB: every typed refusal of an update renders on its own row. */
  const reportUpdateRefusal = (summary: WorkStreamSummary, reason: unknown) => {
    const id = summary.stream.id;
    const text = String(reason instanceof Error ? reason.message : reason);
    const [code, detail] = splitRefusal(text);
    logWarn(["frontend"], "work stream update refused", {
      streamId: id,
      reason: code || "unknown",
    });
    // WSS-FR-QSAF: an uncommitted worktree is settled in the Changes panel, and
    // the refusal names which of the two worktrees holds that work.
    if (
      code === STREAM_ERRORS.dirty ||
      code === STREAM_ERRORS.baseDirty ||
      code === STREAM_ERRORS.baseNotCheckedOut
    ) {
      setSurface({ kind: "update", streamId: id });
      setUpdateDirty({
        streamId: id,
        code,
        paths: detail ? detail.split(", ") : [],
      });
      setOpen(true);
      return;
    }
    // WSS-FR-CJYE: a base branch that moved is told in the window that read it,
    // and the author reopens Update for a new revision. Nothing is re-run here.
    if (code === STREAM_ERRORS.staleBaseRevision) {
      setSurface({ kind: "update", streamId: id });
      setUpdateStale({ streamId: id, text: refusalText(text) });
      setOpen(true);
      return;
    }
    setRowError({ id, text: refusalText(text) });
  };

  /** WSS-FR-BDMU: stop an update that is running. */
  const cancelUpdate = (streamId: string) => {
    logInfo(["frontend"], "work stream update cancellation requested", {
      streamId,
    });
    void api.cancelWorkStreamUpdate(streamId).catch((reason) => {
      // The typed code alone, as every other refusal of this surface is logged:
      // a raw error may carry a path of the author's own.
      logWarn(["frontend"], "work stream update cancellation failed", {
        streamId,
        reason: splitRefusal(String(reason))[0] || "unknown",
      });
    });
  };

  const activate = async (summary: WorkStreamSummary) => {
    // WSS-FR-YCAL / WSS-FR-HGWL: a busy stream is not selectable, and neither
    // is one whose merge call is out. The row already says so, so this is the
    // guard rather than the explanation.
    if (summary.stream.busyRunId || summary.stream.isMissing) return;
    if (merging[summary.stream.id] || updating[summary.stream.id]) return;
    setBusyRow(summary.stream.id);
    const outcome = await onActivate(summary.stream.worktreePath);
    setBusyRow(null);
    if (outcome.ok) {
      close();
      return;
    }
    if (outcome.error) {
      setRowError({ id: summary.stream.id, text: refusalText(outcome.error) });
    }
  };

  return (
    <div className="stream-select" ref={rootRef}>
      <button
        ref={triggerRef}
        type="button"
        className="stream-select__control"
        aria-haspopup="menu"
        aria-expanded={open}
        aria-label={`Work streams: ${label}`}
        data-testid="stream-selector"
        onClick={() => {
          if (open) {
            close();
            return;
          }
          // WSS-FR-XZRD: opening closes every other floating overlay.
          onOpen?.();
          reload();
          setOpen(true);
        }}
      >
        <Icon.Graduate size={12} />
        <span className="stream-select__label">{label}</span>
      </button>

      {open && (
        <div
          className="stream-select__menu menu"
          ref={menuRef}
          role="menu"
          data-testid="stream-menu"
        >
          {/* WSS-FR-SOAS: the listing scrolls inside its own region. */}
          <div className="stream-select__list" data-testid="stream-list">
            {removed.notices.map((notice) => (
              <RemovedNotice
                key={notice.streamId}
                notice={notice}
                onDismiss={(streamId) => void removed.dismiss(streamId)}
              />
            ))}
            {live.length === 0 && removed.notices.length === 0 && (
              // WSS-FR-UTJN: a failed listing is said in place of the empty text.
              <p
                className={`stream-select__empty ${listingFailed ? "stream-select__error" : "t-muted"}`}
                role={listingFailed ? "alert" : undefined}
              >
                {listingFailed ? "Work streams could not be read." : "This project holds no work stream yet."}
              </p>
            )}
            {live.map((summary) => (
              <StreamRow
                key={summary.stream.id}
                summary={summary}
                surface={surface}
                busy={busyRow === summary.stream.id}
                error={
                  rowError?.id === summary.stream.id
                    ? rowError.text
                    : (deleteRefusals[summary.stream.id] ?? null)
                }
                failure={rowError?.id === summary.stream.id ? (rowError.failure ?? null) : null}
                busyDraftName={
                  draftNames[summary.stream.busyRunId ?? ""] ?? null
                }
                merge={merging[summary.stream.id] ?? null}
                mergeOutcome={outcomes[summary.stream.id] ?? null}
                update={updating[summary.stream.id] ?? null}
                dirty={
                  dirtyRefusal?.streamId === summary.stream.id
                    ? dirtyRefusal.paths
                    : null
                }
                updateDirty={
                  updateDirty?.streamId === summary.stream.id
                    ? { code: updateDirty.code, paths: updateDirty.paths }
                    : null
                }
                updateStale={
                  updateStale?.streamId === summary.stream.id
                    ? updateStale.text
                    : null
                }
                onActivate={() => void activate(summary)}
                onOpenSurface={(next) => {
                  setRowError(null);
                  setDeleteRefusals((held) => withoutKey(held, summary.stream.id));
                  setDirtyRefusal(null);
                  setUpdateDirty(null);
                  setUpdateStale(null);
                  setSurface(next);
                }}
                onStartMerge={startMerge}
                onStartMergeWithMessage={startMergeWithMessage}
                onStartUpdate={startUpdate}
                onCancelUpdate={cancelUpdate}
                onOpenRun={(runId) => {
                  // WSS-FR-AWRS: the dropdown closes, and the run opens in
                  // Runs. The surface acts on no run itself (WSS-FR-NRCQ).
                  logInfo(["frontend"], "a merge run was opened in Runs", {
                    streamId: summary.stream.id,
                  });
                  close();
                  onOpenRun(runId);
                }}
                onLeave={() => {
                  // WSS-FR-NTGC / SNV-FR-56: the merge notice opens the change
                  // or its repair run behind the dropdown, so it closes first.
                  logInfo(["frontend"], "a merge notice left the work stream selector", {
                    streamId: summary.stream.id,
                  });
                  close();
                }}
                onResolveUpdate={() => {
                  setResolveError(null);
                  close();
                  setResolvingStream(summary.stream.id);
                }}
                onRefused={(text) => {
                  // WSS-FR-KMHD: starting a delete of the stream ends the answer
                  // of its last merge call.
                  setOutcomes((held) => withoutKey(held, summary.stream.id));
                  setRowError({ id: summary.stream.id, text });
                }}
                onSettled={() => {
                  setOutcomes((held) => withoutKey(held, summary.stream.id));
                  setSurface({ kind: "none" });
                  reload();
                }}
                onOpenChanges={() => {
                  close();
                  onOpenChanges?.();
                }}
                // WSS-FR-KHGP: the dropdown closes first, as it does for the
                // commit message window, so it does not paint over the scrim.
                openPullRequest={openPullRequestFor(openPulls, summary.stream.branch)}
                readingStack={readingStack === summary.stream.id}
                onCreatePullRequest={(row) => {
                  if (readingStack !== null) return;
                  setReadingStack(row.stream.id);
                  // WSS-FR-ALEU: the stack of the branch gives the base.
                  void streamPullRequestSource(row).then((source) => {
                    setReadingStack(null);
                    // The author closed the dropdown while the read ran.
                    if (!openRef.current) return;
                    close();
                    // CPR-FR-IWDK: the row goes with the dropdown, so the
                    // window gives focus back to the Work streams control.
                    triggerRef.current?.focus();
                    onCreatePullRequest?.(source);
                  });
                }}
              />
            ))}
          </div>

          {/* WSS-FR-PDFX: outside the scrolling region, so it is reachable
              however long the listing is. */}
          <div className="menu-sep" />
          <button
            type="button"
            role="menuitem"
            className="btn btn--ghost btn--sm"
            data-testid="stream-new"
            onClick={() => {
              setOpen(false);
              setCreating(true);
            }}
          >
            <Icon.Plus size={12} /> New stream…
          </button>
        </div>
      )}

      {/* WSS-FR-KDVU / WSS-FR-ZMPC: the update resolution window. It stands
          outside the dropdown, so putting the dropdown down leaves it open and
          the author can read the files the update could not settle.
          WSS-FR-PMYA: every act reaches the update operations alone. */}
      {resolutionFor && (
        <StreamUpdateResolution
          streamName={resolutionFor.summary.stream.name}
          streamBranch={resolutionFor.summary.stream.branch}
          subject={resolutionFor.subject}
          busy={resolving}
          onClose={closeResolution}
          onSend={(answers) =>
            driveUpdate(
              resolutionFor.subject.streamId,
              () =>
                api.answerWorkStreamUpdateEscalation(
                  resolutionFor.subject.streamId,
                  answers,
                ),
              { inlineRefusal: true },
            )
          }
          onRetry={() => {
            // The refusal is rendered by `driveUpdate`; nothing waits on the
            // rejection here, so it is settled rather than left unhandled.
            void driveUpdate(resolutionFor.subject.streamId, () =>
              api.retryWorkStreamUpdate(resolutionFor.subject.streamId),
            ).catch(() => {});
          }}
          onCancelUpdate={() => cancelUpdate(resolutionFor.subject.streamId)}
          onDismissUpdate={() => {
            void driveUpdate(resolutionFor.subject.streamId, () =>
              api.clearWorkStreamUpdate(resolutionFor.subject.streamId),
            )
              .then(() => closeResolution())
              // A dismissal the backend refused leaves the window standing with
              // the refusal on it, rather than closing over a record that is
              // still there.
              .catch(() => {});
          }}
          error={resolveError}
        />
      )}

      {/* WSS-FR-YHCT / WSS-FR-LWZB: the merge prompt of a temporary stream. */}
      {temporary.prompt && (
        <MergePrompt
          summary={temporary.prompt}
          onYes={() => confirmTemporaryMerge(temporary.prompt!)}
          onNo={() => temporary.answerPrompt(temporary.prompt!.stream.id)}
        />
      )}

      {creating && (
        <NewStreamDialog
          activeBranch={activeBranch ?? ""}
          returnFocus={triggerRef.current}
          onClose={() => setCreating(false)}
          onCreated={() => {
            setCreating(false);
            reload();
          }}
        />
      )}
    </div>
  );
}


/** A copy of a keyed record without one key. */
function withoutKey<T>(held: Record<string, T>, key: string): Record<string, T> {
  if (!(key in held)) return held;
  const next = { ...held };
  delete next[key];
  return next;
}
