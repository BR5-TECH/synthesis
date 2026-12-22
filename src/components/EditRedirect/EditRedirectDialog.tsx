/**
 * The choice of where the first change of a file goes
 * (`../../../specifications/ui/EDR-edit-redirect.md` EDR-FR-BKLM to
 * EDR-FR-BNWF).
 *
 * The shell mounts it for the request of `state/editRedirectRequests`. It is
 * modal, takes focus on its first choice, keeps focus inside itself, and
 * returns focus to the editing surface when it closes.
 */
import { useEffect, useRef, useState } from "react";

import * as api from "../../api";
import { isImeComposing } from "../../imeComposition";
import { useModalFocus } from "../../hooks/useModalFocus";
import { logInfo, logWarn } from "../../logging";
import { chooseEditRedirect } from "../../state/editRedirect";
import {
  settleEditRedirectRequest,
  type EditRedirectRequest,
} from "../../state/editRedirectRequests";
import { isStreamBusy, type WorkStreamSummary } from "../../types";
import { refusalText } from "../WorkStreamSelector/refusals";

type Kind = "new_stream" | "stream" | "direct";

/** EDR-FR-TOHN: the name of the file without its folder and its extension. */
export function defaultStreamName(fileName: string): string {
  const dot = fileName.lastIndexOf(".");
  return dot > 0 ? fileName.slice(0, dot) : fileName;
}

export function EditRedirectDialog({ request }: { request: EditRedirectRequest }) {
  const { branch, fileName } = request;
  const [kind, setKind] = useState<Kind>("new_stream");
  const [name, setName] = useState(() => defaultStreamName(fileName));
  const [streams, setStreams] = useState<WorkStreamSummary[] | null>(null);
  const [streamsError, setStreamsError] = useState<string | null>(null);
  const [streamId, setStreamId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const surfaceRef = useRef<HTMLDivElement>(null);
  const firstRef = useRef<HTMLInputElement>(null);
  const [opener] = useState(() => document.activeElement as HTMLElement | null);

  // EDR-FR-UQDM: the kind of the choice and the stream id, never a path.
  const close = (answer: Parameters<typeof settleEditRedirectRequest>[0]) => {
    settleEditRedirectRequest(answer);
  };
  const cancel = () => {
    if (busy) return;
    logInfo(["frontend"], "edit redirect cancelled", {});
    close(null);
  };

  // EDR-FR-LSYD: the live streams, with the stream whose working copy is gone left out.
  useEffect(() => {
    let live = true;
    api
      .listWorkStreams()
      .then((all) => {
        if (!live) return;
        setStreams(all.filter((s) => !s.stream.isMissing && !s.branchMissing));
      })
      .catch((e) => {
        if (!live) return;
        logWarn(["frontend"], "edit redirect could not list the streams", { error: String(e) });
        setStreams([]);
        setStreamsError(String(e));
      });
    return () => {
      live = false;
    };
  }, []);

  useModalFocus(surfaceRef, cancel, {
    returnFocus: opener,
    initialFocus: () => firstRef.current,
    capture: true,
  });

  const noStreams = streams !== null && streams.length === 0;
  const chosenStream = streams?.find((s) => s.stream.id === streamId) ?? null;
  const canContinue =
    !busy &&
    (kind === "direct" ||
      (kind === "new_stream" && name.trim() !== "") ||
      (kind === "stream" && chosenStream !== null));

  const submit = async () => {
    if (!canContinue) return;
    setError(null);
    if (kind === "direct") {
      logInfo(["frontend"], "edit redirect choice made", { kind: "direct" });
      close({ kind: "direct" });
      return;
    }
    setBusy(true);
    try {
      const redirect = await chooseEditRedirect(
        kind === "new_stream"
          ? { kind: "new_stream", name: name.trim() }
          : { kind: "stream", streamId: chosenStream!.stream.id },
      );
      logInfo(["frontend"], "edit redirect choice made", {
        kind,
        streamId: redirect.kind === "stream" ? redirect.streamId : "",
      });
      close({ kind: "stream", redirect });
    } catch (e) {
      // EDR-FR-VCPA: the refusal in words, the name as typed, the dialog open.
      setBusy(false);
      logWarn(["frontend"], "edit redirect choice refused", { kind, error: String(e) });
      setError(refusalText(String(e)));
    }
  };

  const action = kind === "new_stream" ? "Create stream" : kind === "stream" ? "Use stream" : "Continue";

  return (
    <div
      className="scrim"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) cancel();
      }}
    >
      <div
        ref={surfaceRef}
        className="modal edit-redirect"
        role="dialog"
        aria-modal="true"
        aria-labelledby="edit-redirect-title"
        aria-describedby="edit-redirect-text"
        data-testid="edit-redirect-dialog"
      >
        <div className="modal__head">
          <h2 className="modal__title" id="edit-redirect-title">
            Where does this edit go?
          </h2>
        </div>
        <div className="modal__body">
          <p className="edit-redirect__text" id="edit-redirect-text">
            You are on <code className="edit-redirect__branch">{branch}</code>. You stay on it
            whatever you choose.
          </p>
          <fieldset className="edit-redirect__choices" disabled={busy}>
            <legend className="sr-only">Where the edit goes</legend>
            <label className="edit-redirect__choice">
              <input
                ref={firstRef}
                type="radio"
                name="edit-redirect-kind"
                checked={kind === "new_stream"}
                onChange={() => setKind("new_stream")}
              />
              <span>New stream</span>
            </label>
            {kind === "new_stream" && (
              <label className="picker-field edit-redirect__panel">
                <span className="picker-field__label">Stream name</span>
                <input
                  className="input"
                  value={name}
                  onChange={(e) => setName(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" && !isImeComposing(e)) void submit();
                  }}
                  aria-invalid={error !== null}
                  aria-describedby={error ? "edit-redirect-error" : undefined}
                />
              </label>
            )}
            <label className="edit-redirect__choice">
              <input
                type="radio"
                name="edit-redirect-kind"
                checked={kind === "stream"}
                disabled={noStreams}
                onChange={() => setKind("stream")}
              />
              <span>In-flight stream</span>
            </label>
            {noStreams && (
              <p className="edit-redirect__panel t-ui-xs t-muted">
                {streamsError
                  ? "The streams of the project could not be read, so none can be chosen."
                  : "The project has no stream yet. Create a new stream."}
              </p>
            )}
            {kind === "stream" && streams && streams.length > 0 && (
              <ul className="edit-redirect__streams edit-redirect__panel">
                {streams.map(({ stream }) => (
                  <li key={stream.id}>
                    <label className="edit-redirect__stream">
                      <input
                        type="radio"
                        name="edit-redirect-stream"
                        checked={streamId === stream.id}
                        onChange={() => setStreamId(stream.id)}
                      />
                      <span className="edit-redirect__stream-name">{stream.name}</span>
                      <code className="edit-redirect__branch">{stream.branch}</code>
                      {isStreamBusy(stream) && (
                        <span className="t-ui-xs t-muted">a run holds this stream</span>
                      )}
                    </label>
                  </li>
                ))}
              </ul>
            )}
            <label className="edit-redirect__choice">
              <input
                type="radio"
                name="edit-redirect-kind"
                checked={kind === "direct"}
                onChange={() => setKind("direct")}
              />
              <span>
                Write to <code className="edit-redirect__branch">{branch}</code>
              </span>
            </label>
          </fieldset>
          {error && (
            <p className="edit-redirect__error" id="edit-redirect-error" role="alert">
              {error}
            </p>
          )}
        </div>
        <div className="modal__actions">
          <button type="button" className="btn btn--ghost" disabled={busy} onClick={cancel}>
            Cancel
          </button>
          <button
            type="button"
            className="btn btn--primary"
            disabled={!canContinue}
            onClick={() => void submit()}
            data-testid="edit-redirect-continue"
          >
            {action}
          </button>
        </div>
      </div>
    </div>
  );
}
