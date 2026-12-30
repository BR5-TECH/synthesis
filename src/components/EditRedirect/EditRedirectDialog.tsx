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
import { logInfo, logWarn } from "../../logging";
import { chooseEditRedirect } from "../../state/editRedirect";
import {
  settleEditRedirectRequest,
  type EditRedirectRequest,
} from "../../state/editRedirectRequests";
import { isStreamBusy } from "../../types";
import { refusalText } from "../WorkStreamSelector/refusals";
import { DialogFrame, StreamName } from "./DialogFrame";
import { defaultStreamName } from "./streamName";

export { defaultStreamName } from "./streamName";

type Kind = "new_stream" | "stream" | "direct";

/** A stream of the author, or the branch of a task. */
interface Row {
  id: string;
  name: string;
  branch: string;
  busy: boolean;
}

/** EDR-FR-LSYD: the live streams, and then the branches of the open tasks. */
async function readRows(): Promise<Row[]> {
  const places = api.getEditDestinations(null).catch((e: unknown) => {
    logWarn(["frontend"], "edit redirect could not list the branches of the tasks", { error: String(e) });
    return null;
  });
  const own = (await api.listWorkStreams())
    .filter((s) => !s.stream.isMissing && !s.branchMissing)
    .map(({ stream }) => ({ id: stream.id, name: stream.name, branch: stream.branch, busy: isStreamBusy(stream) }));
  const ofTasks = ((await places)?.options ?? []).flatMap((o) =>
    o.isTask && o.destination.kind === "stream" ? [{ id: o.destination.streamId, name: o.name, branch: o.branch ?? "", busy: o.busy }] : [],
  );
  return [...own, ...ofTasks];
}

export function EditRedirectDialog({ request }: { request: EditRedirectRequest }) {
  const { branch, fileName } = request;
  const [kind, setKind] = useState<Kind>("new_stream");
  const [name, setName] = useState(() => defaultStreamName(fileName));
  const [streams, setStreams] = useState<Row[] | null>(null);
  const [streamsError, setStreamsError] = useState<string | null>(null);
  const [streamId, setStreamId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const firstRef = useRef<HTMLInputElement>(null);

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
    readRows()
      .then((all) => {
        if (live) setStreams(all);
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

  const noStreams = streams !== null && streams.length === 0;
  const chosenStream = streams?.find((s) => s.id === streamId) ?? null;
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
          : { kind: "stream", streamId: chosenStream!.id },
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
    <DialogFrame
      text={
        <>
          You are on <code className="edit-redirect__branch">{branch}</code>. You stay on it
          whatever you choose.
        </>
      }
      error={error}
      busy={busy}
      primary={action}
      canContinue={canContinue}
      initialFocus={firstRef}
      onCancel={cancel}
      onSubmit={() => void submit()}
      testId="edit-redirect-dialog"
    >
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
        <StreamName
          value={name}
          invalid={error !== null}
          onChange={setName}
          onEnter={(e) => {
            if (e.key === "Enter" && !isImeComposing(e)) void submit();
          }}
        />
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
          {streams.map((stream) => (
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
                {stream.busy && (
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
    </DialogFrame>
  );
}
