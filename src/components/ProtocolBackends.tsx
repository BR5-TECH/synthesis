/**
 * The Protocol backends part of the Agentic AI section
 * (`PAS-protocol-agent-settings.md` PAS-FR-QHEN through PAS-FR-OYCL, and
 * `AII-ai-integrations.md` AII-FR-RVKD). It stands below the CLI tab strip
 * and the open tab's panel. It changes no tab, and no tab changes it.
 *
 * The part reads "list protocol backends" once when it mounts. That read
 * sends no network request (PAS non-functional requirements). The backend
 * dialog opens from a row or from **Add backend** (PAS-FR-EAJR).
 */
import { useCallback, useEffect, useRef, useState } from "react";

import * as api from "../api";
import { logInfo, logWarn } from "../logging";
import type { GraduationStage, ProtocolBackend } from "../types";
import { ProtocolBackendDialog } from "./ProtocolBackendDialog";
import { errorCodeOf } from "./protocolBackendForm";
import {
  causeWords,
  protocolLabel,
  stageLabel,
  stateLabel,
  transportLabel,
} from "./protocolBackendText";

const STAGES: GraduationStage[] = ["work", "review"];

/**
 * Which dialog is open: a stored backend by id, or a new one. `session` keys
 * the dialog, so a new backend keeps its dialog when its first verification
 * gives it an id.
 */
type OpenDialog = { id: string | null; session: number };

/** PAS-FR-OYCL: the words of one stage mark. */
export function stageMarkName(backend: ProtocolBackend, stage: GraduationStage): string {
  const suitability = backend.suitability[stage];
  const words = suitability.serves ? "serves this stage" : causeWords(suitability.cause);
  return `${stageLabel(stage)}: ${words}`;
}

/** PAS-FR-FDPK: one row of a backend. Activating it opens the dialog. */
function BackendRow({
  backend,
  onOpen,
}: {
  backend: ProtocolBackend;
  onOpen: (event: React.MouseEvent<HTMLButtonElement>) => void;
}) {
  const transport = transportLabel(backend.transport);
  return (
    <li>
      <button
        type="button"
        className="protocol-backend"
        data-testid={`protocol-backend-${backend.id}`}
        onClick={onOpen}
      >
        <span className="protocol-backend__name">{backend.name}</span>
        <span className="protocol-backend__protocol">
          <span className="badge badge--accent" data-testid="protocol-backend-protocol">
            {protocolLabel(backend.protocol)}
          </span>
          {transport && (
            <span className="protocol-backend__transport" data-testid="protocol-backend-transport">
              {transport}
            </span>
          )}
        </span>
        {/* PAS-FR-KVMI: only `Verified` uses the success colour. */}
        <span
          className={backend.state === "verified" ? "badge badge--ok" : "badge"}
          data-testid="protocol-backend-state"
          data-state={backend.state}
        >
          {stateLabel(backend.state)}
        </span>
        <span className="protocol-backend__marks">
          {STAGES.map((stage) => {
            const serves = backend.suitability[stage].serves;
            const name = stageMarkName(backend, stage);
            return (
              <span
                key={stage}
                role="img"
                aria-label={name}
                title={name}
                className={
                  serves
                    ? "protocol-backend__mark protocol-backend__mark--serves"
                    : "protocol-backend__mark"
                }
                data-testid={`protocol-backend-mark-${stage}`}
                data-serves={serves}
              >
                <span aria-hidden="true">
                  {stage === "work" ? "W" : "R"}
                  {serves ? "✓" : "–"}
                </span>
              </span>
            );
          })}
        </span>
      </button>
    </li>
  );
}

export function ProtocolBackends() {
  const [backends, setBackends] = useState<ProtocolBackend[] | null>(null);
  const [loadFailed, setLoadFailed] = useState(false);
  const [open, setOpen] = useState<OpenDialog | null>(null);
  const opener = useRef<HTMLElement | null>(null);
  const sessions = useRef(0);
  const alive = useRef(true);

  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
    };
  }, []);

  // PAS-FR-WTCV: one read when the part mounts, and again on Try again.
  const load = useCallback(async () => {
    setLoadFailed(false);
    setBackends(null);
    try {
      const list = await api.listProtocolBackends();
      if (!alive.current) return;
      // An answer that is not a list is a failed read, not a crash.
      if (!Array.isArray(list)) throw new Error("malformed");
      setBackends(list);
      logInfo(["frontend", "ai"], "protocol backends read", { count: list.length });
    } catch (e) {
      if (!alive.current) return;
      setLoadFailed(true);
      logWarn(["frontend", "ai"], "protocol backends read failed", {
        error: errorCodeOf(e),
      });
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const openDialog = (id: string | null, event: React.MouseEvent<HTMLElement>) => {
    opener.current = event.currentTarget;
    logInfo(["frontend", "ai"], "protocol backend dialog opened", { id });
    sessions.current += 1;
    setOpen({ id, session: sessions.current });
  };

  // A verification or a settings change returns the whole record. It takes
  // the place of the stored row, or, for a new backend, goes to the end.
  const onSaved = (saved: ProtocolBackend) => {
    setBackends((list) => {
      const rows = list ?? [];
      return rows.some((b) => b.id === saved.id)
        ? rows.map((b) => (b.id === saved.id ? saved : b))
        : [...rows, saved];
    });
    // A new backend exists now, so the dialog follows its id.
    setOpen((current) =>
      current && current.id === null ? { id: saved.id, session: current.session } : current,
    );
  };

  const dialogBackend =
    open && open.id !== null ? (backends ?? []).find((b) => b.id === open.id) ?? null : null;

  return (
    <div className="protocol-backends" data-testid="protocol-backends">
      <div className="protocol-backends__head">
        <h3 className="protocol-backends__title" id="protocol-backends-heading">
          Protocol backends
        </h3>
        <button
          type="button"
          className="btn btn--default btn--sm"
          onClick={(event) => openDialog(null, event)}
        >
          Add backend
        </button>
      </div>
      <p className="t-ui-sm t-muted protocol-backends__intro">
        Bind one to the Work or Review stage of a project in Project settings → Implementation.
      </p>

      {backends === null && !loadFailed && (
        <p className="t-ui-sm t-muted" role="status" data-testid="protocol-backends-loading">
          Reading the protocol backends…
        </p>
      )}

      {loadFailed && (
        <p className="protocol-backends__error" role="alert" data-testid="protocol-backends-error">
          The protocol backends could not be read.
          <button type="button" className="btn btn--ghost btn--sm" onClick={() => void load()}>
            Try again
          </button>
        </p>
      )}

      {backends !== null && backends.length === 0 && (
        <p className="t-ui-sm t-muted protocol-backends__empty" data-testid="protocol-backends-empty">
          Add an A2A agent by its URL, or an ACP agent by its endpoint or its container image.
        </p>
      )}

      {backends !== null && backends.length > 0 && (
        <ul className="protocol-backends__list" aria-labelledby="protocol-backends-heading">
          {backends.map((backend) => (
            <BackendRow
              key={backend.id}
              backend={backend}
              onOpen={(event) => openDialog(backend.id, event)}
            />
          ))}
        </ul>
      )}

      {open && (
        <ProtocolBackendDialog
          key={open.session}
          backend={dialogBackend}
          onSaved={onSaved}
          onRemoved={(list) => setBackends(list)}
          onClose={() => setOpen(null)}
          returnFocus={opener.current}
        />
      )}
    </div>
  );
}
