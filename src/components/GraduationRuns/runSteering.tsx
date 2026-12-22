/**
 * The run steering part of the selected run's region
 * (`../../../specifications/ui/RSG-run-steering.md`, GRU-FR-UEYS).
 *
 * It names the backend the live turn runs on (RSG-FR-JKVA), shows the
 * permission requests that wait for the author (RSG-FR-YKGB, RSG-FR-VQDN,
 * RSG-FR-GTLH), and holds the steer composer, the pending rows, and the
 * Author steering section (`steerComposer.tsx`).
 */

import { useCallback, useEffect, useRef, useState } from "react";

import * as api from "../../api";
import { logInfo, logWarn } from "../../logging";
import {
  graduationErrorMessage,
  pendingPermissionsOf,
  queuedSteeringOf,
  steeringLogOf,
  permissionButtonTone,
  PERMISSION_ENDED_LINE,
  turnStageWord,
  type PermissionButtonTone,
} from "../../state/graduation";
import type {
  AgenticVendorId,
  GraduationRun,
  LiveTurn,
  PendingPermission,
  ProtocolTransport,
} from "../../types";
import { vendorName } from "../GraduationStageClis";
import { transportLabel } from "../protocolBackendText";
import {
  AuthorSteering,
  CliSteeringLine,
  PendingSteeringRows,
  SteerComposer,
} from "./steerComposer";
import { focusAfterLeaving, focusIsDropped, PENDING_ITEM, PERMISSION_ITEM } from "./steeringFocus";

/** GXD-FR-DMEX: the refusal of a request that is no longer pending. */
const NOT_PENDING = "permission_not_pending";

/**
 * RSG-FR-JKVA: the words of the backend chip: `Work · Claude Code`,
 * `Review · ACP · Gemini coder (WebSocket)`, or `Review · A2A · Acme reviewer`
 * for an A2A backend, whose protocol stands in place of the transport.
 */
export function backendChipText(turn: LiveTurn): string {
  const stage = turnStageWord(turn.turnKind);
  const backend = turn.backend;
  if (backend.kind === "cli") return `${stage} · ${vendorName(backend.vendor as AgenticVendorId)}`;
  if (backend.protocol === "a2a") return `${stage} · A2A · ${backend.name}`;
  const transport = transportLabel(backend.transport as ProtocolTransport);
  return transport
    ? `${stage} · ACP · ${backend.name} (${transport})`
    : `${stage} · ACP · ${backend.name}`;
}

const TONE_CLASS: Record<PermissionButtonTone, string> = {
  allow_primary: "btn btn--sm btn--primary",
  allow_secondary: "btn btn--sm btn--default",
  reject: "btn btn--sm btn--danger",
  neutral: "btn btn--sm btn--ghost",
};

interface PermissionCardProps {
  runId: string;
  permission: PendingPermission;
  onAnswered: () => void;
  onEnded: (requestId: string) => void;
  /** The card is done, so focus goes to the next card or to the composer. */
  onLeave: (requestId: string) => void;
}

/** RSG-FR-YKGB / RSG-FR-VQDN: one permission request and its options. */
function PermissionCard({ runId, permission, onAnswered, onEnded, onLeave }: PermissionCardProps) {
  // RSG-FR-VQDN: the buttons stay disabled until the answer settles. An
  // accepted answer keeps them disabled until the reload removes the card.
  const [sending, setSending] = useState(false);
  const [accepted, setAccepted] = useState(false);
  const [refusal, setRefusal] = useState<string | null>(null);
  const actions = useRef<HTMLDivElement>(null);
  // The option whose button gets focus again after a refusal enables it.
  const refocus = useRef<string | null>(null);

  useEffect(() => {
    if (sending || accepted || refocus.current === null) return;
    const optionId = refocus.current;
    refocus.current = null;
    // Focus that the author moved to another control stays there.
    if (!focusIsDropped() && !actions.current?.contains(document.activeElement)) return;
    const buttons = Array.from(actions.current?.querySelectorAll("button") ?? []);
    buttons.find((button) => button.dataset.optionId === optionId)?.focus();
  }, [sending, accepted]);

  const answer = (optionId: string) => {
    setSending(true);
    setRefusal(null);
    refocus.current = null;
    logInfo(["frontend"], "graduation permission answer sent", {
      runId,
      requestId: permission.id,
      optionId,
    });
    api
      .answerGraduationPermission(runId, permission.id, optionId)
      .then(() => {
        // Focus moves before the buttons of this card stay disabled.
        onLeave(permission.id);
        setAccepted(true);
        onAnswered();
      })
      .catch((error: unknown) => {
        const reason = String(error);
        logWarn(["frontend"], "graduation permission answer refused", {
          runId,
          requestId: permission.id,
          reason: reason.split(":")[0],
        });
        // RSG-FR-GTLH: a request that is no longer pending loses its card.
        if (reason.startsWith(NOT_PENDING)) {
          onLeave(permission.id);
          onEnded(permission.id);
          onAnswered();
          return;
        }
        refocus.current = optionId;
        setRefusal(graduationErrorMessage(reason));
      })
      .finally(() => setSending(false));
  };

  const headingId = `graduation-permission-${permission.id}`;
  return (
    <section
      className="graduation__permission"
      aria-labelledby={headingId}
      data-permission-id={permission.id}
      data-testid="graduation-permission"
    >
      <h4 id={headingId} className="graduation__permission-heading t-eyebrow">
        The agent asks for permission
      </h4>
      <p className="graduation__permission-title">
        <span data-testid="graduation-permission-title">{permission.title}</span>
        <span className="graduation__permission-kind t-meta"> · {permission.kind}</span>
      </p>
      {permission.command ? (
        <code className="graduation__permission-target" data-testid="graduation-permission-command">
          {permission.command}
        </code>
      ) : null}
      {permission.paths.length > 0 ? (
        <ul className="graduation__permission-paths" data-testid="graduation-permission-paths">
          {permission.paths.map((path) => (
            <li key={path}>
              <code className="graduation__permission-target">{path}</code>
            </li>
          ))}
        </ul>
      ) : null}
      <div ref={actions} className="graduation__permission-actions">
        {permission.options.map((option) => (
          <button
            key={option.optionId}
            type="button"
            className={TONE_CLASS[permissionButtonTone(option.kind)]}
            data-tone={permissionButtonTone(option.kind)}
            data-option-id={option.optionId}
            disabled={sending || accepted}
            onClick={() => answer(option.optionId)}
          >
            {option.name}
          </button>
        ))}
      </div>
      {refusal ? (
        <p className="graduation__permission-refusal t-meta" role="alert">
          {refusal}
        </p>
      ) : null}
    </section>
  );
}

interface Announcement {
  /** A new key for each announcement, so a repeated text is read again. */
  seq: number;
  text: string;
}

/**
 * RSG non-functional requirements: the text that announces the permission
 * cards that appeared since the last render. A card is announced once, so a
 * render of the region that keeps the same cards announces nothing.
 */
function usePermissionAnnouncement(pending: PendingPermission[]): Announcement | null {
  const [announcement, setAnnouncement] = useState<Announcement | null>(null);
  const announced = useRef(new Set<string>());
  const fresh = pending.filter((permission) => !announced.current.has(permission.id));
  const freshKey = fresh.map((permission) => permission.id).join("\n");
  useEffect(() => {
    // Read the set again: a second run of the effect announces nothing twice.
    const unsaid = fresh.filter((permission) => !announced.current.has(permission.id));
    if (unsaid.length === 0) return;
    for (const permission of unsaid) announced.current.add(permission.id);
    const text = unsaid
      .map((permission) => `The agent asks for permission: ${permission.title}`)
      .join(". ");
    setAnnouncement((current) => ({ seq: (current?.seq ?? 0) + 1, text }));
    // `freshKey` names the new cards; `fresh` is a new array on each render.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [freshKey]);
  return announcement;
}

export interface RunSteeringProps {
  run: GraduationRun;
  /**
   * The backend accepted or refused an answer, a message, or a withdrawal,
   * so the run is read again.
   */
  onAnswered: () => void;
}

/**
 * GRU-FR-UEYS: the run steering part. Keyed by the run at its host, so the
 * requests that ended for one run do not show for another, and the composer
 * keeps its text while the region re-renders.
 */
export function RunSteering({ run, onAnswered }: RunSteeringProps) {
  const [ended, setEnded] = useState<string[]>([]);
  const root = useRef<HTMLDivElement>(null);
  const live = run.liveTurn ?? null;
  const pending = pendingPermissionsOf(run).filter((permission) => !ended.includes(permission.id));
  const log = steeringLogOf(run);
  const queued = queuedSteeringOf(run);
  const announcement = usePermissionAnnouncement(pending);
  const leaveCard = useCallback(
    (id: string) => focusAfterLeaving(root.current, PERMISSION_ITEM, id),
    [],
  );
  const leaveRow = useCallback(
    (id: string) => focusAfterLeaving(root.current, PENDING_ITEM, id),
    [],
  );
  if (!live && pending.length === 0 && ended.length === 0 && log.length === 0) return null;
  return (
    <div
      ref={root}
      className="graduation__steering"
      // The last place for focus when no card, row, or composer remains.
      tabIndex={-1}
      data-testid="graduation-run-steering"
    >
      {/* RSG non-functional requirements: a new card is announced once. The
          region stays in the document, so a change of its text is read. */}
      <p
        className="sr-only"
        role="status"
        aria-live="polite"
        data-testid="graduation-permission-announcement"
      >
        {announcement ? <span key={announcement.seq}>{announcement.text}</span> : null}
      </p>
      {live ? (
        <p className="graduation__steering-head">
          <span className="graduation__backend-chip" data-testid="graduation-backend-chip">
            {backendChipText(live)}
          </span>
        </p>
      ) : null}
      {pending.map((permission) => (
        <PermissionCard
          key={permission.id}
          runId={run.id}
          permission={permission}
          onAnswered={onAnswered}
          onEnded={(id) => setEnded((held) => (held.includes(id) ? held : [...held, id]))}
          onLeave={leaveCard}
        />
      ))}
      {ended.length > 0 ? (
        <p className="t-meta" role="status" data-testid="graduation-permission-ended">
          {PERMISSION_ENDED_LINE}
        </p>
      ) : null}
      {/* RSG-FR-CHUQ / RSG-FR-XAEI: the composer of a steerable turn, or the
          line of a CLI turn in its place. */}
      {live?.steerable ? (
        <SteerComposer runId={run.id} onSent={onAnswered} delivery={live.delivery ?? "prompt"} />
      ) : null}
      {live && !live.steerable && live.backend.kind === "cli" ? <CliSteeringLine /> : null}
      <PendingSteeringRows
        runId={run.id}
        entries={queued}
        onWithdrawn={onAnswered}
        onLeave={leaveRow}
      />
      <AuthorSteering entries={log} />
    </div>
  );
}
