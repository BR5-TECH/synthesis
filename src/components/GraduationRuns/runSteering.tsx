/**
 * The run steering part of the selected run's region
 * (`../../../specifications/ui/RSG-run-steering.md`, GRU-FR-UEYS).
 *
 * It names the backend the live turn runs on (RSG-FR-JKVA), shows the
 * permission requests that wait for the author (RSG-FR-YKGB, RSG-FR-VQDN,
 * RSG-FR-GTLH), and holds the steer composer, the pending rows, and the
 * Author steering section (`steerComposer.tsx`).
 */

import { useState } from "react";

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
}

/** RSG-FR-YKGB / RSG-FR-VQDN: one permission request and its options. */
function PermissionCard({ runId, permission, onAnswered, onEnded }: PermissionCardProps) {
  // RSG-FR-VQDN: the buttons stay disabled until the answer settles. An
  // accepted answer keeps them disabled until the reload removes the card.
  const [sending, setSending] = useState(false);
  const [accepted, setAccepted] = useState(false);
  const [refusal, setRefusal] = useState<string | null>(null);

  const answer = (optionId: string) => {
    setSending(true);
    setRefusal(null);
    logInfo(["frontend"], "graduation permission answer sent", {
      runId,
      requestId: permission.id,
      optionId,
    });
    api
      .answerGraduationPermission(runId, permission.id, optionId)
      .then(() => {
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
          onEnded(permission.id);
          onAnswered();
          return;
        }
        setRefusal(graduationErrorMessage(reason));
      })
      .finally(() => setSending(false));
  };

  const headingId = `graduation-permission-${permission.id}`;
  return (
    <section
      className="graduation__permission"
      aria-labelledby={headingId}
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
      <div className="graduation__permission-actions">
        {permission.options.map((option) => (
          <button
            key={option.optionId}
            type="button"
            className={TONE_CLASS[permissionButtonTone(option.kind)]}
            data-tone={permissionButtonTone(option.kind)}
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
  const live = run.liveTurn ?? null;
  const pending = pendingPermissionsOf(run).filter((permission) => !ended.includes(permission.id));
  const log = steeringLogOf(run);
  const queued = queuedSteeringOf(run);
  if (!live && pending.length === 0 && ended.length === 0 && log.length === 0) return null;
  return (
    <div className="graduation__steering" data-testid="graduation-run-steering">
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
        />
      ))}
      {ended.length > 0 ? (
        <p className="t-meta" role="status" data-testid="graduation-permission-ended">
          {PERMISSION_ENDED_LINE}
        </p>
      ) : null}
      {/* RSG-FR-CHUQ / RSG-FR-XAEI: the composer of a steerable turn, or the
          line of a CLI turn in its place. */}
      {live?.steerable ? <SteerComposer runId={run.id} onSent={onAnswered} /> : null}
      {live && !live.steerable && live.backend.kind === "cli" ? <CliSteeringLine /> : null}
      <PendingSteeringRows runId={run.id} entries={queued} onWithdrawn={onAnswered} />
      <AuthorSteering entries={log} />
    </div>
  );
}
