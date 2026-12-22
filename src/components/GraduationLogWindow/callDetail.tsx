/**
 * What one call ran, and what came back
 * (`../../../specifications/ui/GLW-graduation-log-window.md` GLW-FR-CVXF,
 * GLW-FR-VIUD).
 *
 * Every text is untrusted, and renders as escaped plain text (GLW-FR-SHAF).
 */

import { useEffect, useLayoutEffect, useState } from "react";

import { readGraduationCallDetail } from "../../api";
import { logDebug } from "../../logging";
import { plainOutput } from "../../state/graduation";
import type {
  GraduationCallDetail,
  GraduationCallPatch,
  GraduationLogPassScope,
  GraduationLogRow,
} from "../../types";

/** The scope that the rows of a log were read for. */
export interface RowScope {
  runId: string;
  phaseId: string;
  pass: GraduationLogPassScope;
}

const SIGN: Record<string, string> = { add: "+", del: "−" };

function Patch({ patch }: { patch: GraduationCallPatch }) {
  const numbered = patch.lines.some((line) => line.old || line.new);
  return (
    <div className="glw-detail__patch" data-testid="glw-detail-patch">
      {patch.lines.map((line, at) => (
        // The lines of one patch never change, so their place is their key.
        <div key={at} className="diff-line" data-kind={line.kind}>
          {numbered && <span className="diff-line__gutter">{line.new ?? line.old ?? ""}</span>}
          <span className="diff-line__sign">{SIGN[line.kind] ?? ""}</span>
          <span className="diff-line__text">{line.text}</span>
        </div>
      ))}
    </div>
  );
}

function Note({ children }: { children: string }) {
  return <p className="glw-detail__note">{children}</p>;
}

function Output({ detail, row }: { detail: GraduationCallDetail; row: GraduationLogRow }) {
  if (detail.patch && row.call?.outcome !== "failed") return <Patch patch={detail.patch} />;
  if (!detail.output) {
    return <Note>{row.call?.outcome === "running" ? "No output yet." : "No output was kept."}</Note>;
  }
  const text = plainOutput(detail.output.text).trimEnd();
  if (text === "") return <Note>No output.</Note>;
  return (
    <pre className="glw-detail__text" data-testid="glw-detail-output">
      {text}
    </pre>
  );
}

export function CallDetail({
  scope,
  row,
  onDrawn,
}: {
  scope: RowScope;
  row: GraduationLogRow;
  onDrawn?: () => void;
}) {
  const [detail, setDetail] = useState<GraduationCallDetail | null>(null);
  useLayoutEffect(() => {
    if (detail) onDrawn?.();
  }, [detail, onDrawn]);
  const [failed, setFailed] = useState(false);
  const [attempt, setAttempt] = useState(0);
  const { runId, phaseId, pass } = scope;
  const passKey = JSON.stringify(pass);
  const { sequence } = row;
  // GLW-FR-VIUD: read again when the call ends. A row of a subagent changes
  // with each of its rows, which changes nothing here.
  const revision = `${row.call?.outcome}|${row.call?.endedAt}|${row.call?.detail}`;

  useEffect(() => {
    let cancelled = false;
    setFailed(false);
    readGraduationCallDetail({ runId, phaseId, pass: JSON.parse(passKey), sequence }).then(
      (answer) => {
        if (!cancelled) setDetail(answer);
      },
      () => {
        if (cancelled) return;
        logDebug(["frontend"], "the detail of a call could not be read", {
          runId,
          phaseId,
          sequence,
        });
        setFailed(true);
      },
    );
    return () => {
      cancelled = true;
    };
  }, [runId, phaseId, passKey, sequence, revision, attempt]);

  if (failed && !detail) {
    return (
      <p className="glw-detail__note" role="alert">
        The detail of this call could not be read.{" "}
        <button type="button" className="btn btn--ghost btn--sm" onClick={() => setAttempt((at) => at + 1)}>
          Try again
        </button>
      </p>
    );
  }
  if (!detail) return <p className="glw-detail__note" role="status">Reading the detail…</p>;
  if (detail.state === "not_kept") return <Note>The detail of this call was not kept.</Note>;
  if (detail.state === "none") return <Note>The agent gave no detail for this call.</Note>;
  const cut = detail.input?.cut || detail.output?.cut || detail.patch?.cut;
  return (
    <div className="glw-detail" data-testid="glw-detail">
      {detail.input && (
        <pre className="glw-detail__input" data-testid="glw-detail-input">
          {detail.input.text}
        </pre>
      )}
      <Output detail={detail} row={row} />
      {cut && <Note>A part of this text was cut, because it is longer than 64 KiB.</Note>}
    </div>
  );
}
