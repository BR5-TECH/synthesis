/**
 * The parts of a delegation card row for a task of a remote agent
 * (`../../../specifications/ui/DLC-delegation-card.md` DLC-FR-QZEB to
 * DLC-FR-MRAE). Each text of a remote agent renders as plain text.
 */
import { useState } from "react";

import type { DelegatedTask, RemoteFile, RemoteMessage, RemoteTask } from "../../types";
import { OpenCard } from "../Dashboard/cards/CardParts";
import { sizeText } from "../move/moveText";

/** DLC-FR-MRAE: why a remote task failed, in words. */
const CAUSE_WORDS: Record<string, string> = {
  unreachable: "The remote agent does not answer.",
  rejected: "The remote agent refused the request.",
  tls_untrusted: "The certificate of the remote agent is not trusted.",
  timed_out: "The remote agent did not answer in time.",
  protocol_error: "The remote agent sent an answer that Synthesis cannot use.",
  auth_required: "The remote agent refused the token, or it needs one.",
  remote_failed: "The remote agent reported a failure.",
  connection_lost: "The connection was lost and the job could not be read again.",
  expired: "The job did not end in 7 days.",
  not_offered: "This agent gets no more work.",
  store_failed: "The task could not be saved on this computer.",
  access_unavailable: "The trust or the token of this address could not be read.",
};

/** DLC-FR-XSFT: how many returned files are not kept, and why. */
function NotKept({ notKept }: { notKept: RemoteTask["notKept"] }) {
  const reasons = (
    [
      [notKept.tooLarge, "larger than 25 MB"],
      [notKept.unreadable, "that cannot be read"],
      [notKept.overLimit, "over the limit of 20 files"],
    ] as const
  )
    .filter(([count]) => count > 0)
    .map(([count, why]) => `${count} ${count === 1 ? "file" : "files"} ${why}`);
  if (reasons.length === 0) return null;
  return (
    <p className="delegation__label" data-testid="delegation-not-kept">
      Not kept: {reasons.join(", ")}.
    </p>
  );
}

function SentFiles({ files }: { files: RemoteMessage["files"] }) {
  if (files.length === 0) return null;
  return (
    <ul className="delegation__files" aria-label="Files of the message">
      {files.map((file) => (
        <li key={file.path} className="delegation__file">
          <span className="delegation__path">{file.path}</span>
          <span className="delegation__size">{sizeText(file.size)}</span>
        </li>
      ))}
    </ul>
  );
}

/**
 * DLC-FR-HJNM: the message that waits, in full, with the two answers. It shows
 * without the row being opened.
 */
export function RemoteApproval({
  remote,
  onAnswer,
}: {
  remote: RemoteTask;
  /** Resolves when the answer is recorded or refused. */
  onAnswer: (send: boolean) => Promise<void>;
}) {
  const [busy, setBusy] = useState(false);
  const message = [...remote.messages].reverse().find((m) => m.approval === "waiting");
  if (!message) return null;
  const answer = (send: boolean) => {
    setBusy(true);
    void onAnswer(send).finally(() => setBusy(false));
  };
  return (
    <div
      className="delegation__approval"
      role="group"
      aria-label={`Message to ${remote.agentName} that waits for approval`}
      data-testid="delegation-approval"
    >
      <OpenCard
        title="Send this message?"
        lead={
          // WebKit gives a box that scrolls no focus of its own.
          <span className="delegation__message" role="group" aria-label="Message" tabIndex={0}>
            {message.brief}
          </span>
        }
        facts={[
          ["To", <span className="delegation__path">{remote.destination}</span>],
          ["Files", message.files.length > 0 ? <SentFiles files={message.files} /> : null],
        ]}
        actions={
          <>
            <button
              type="button"
              className="btn btn--primary btn--sm"
              disabled={busy}
              onClick={() => answer(true)}
            >
              Send
            </button>
            <button
              type="button"
              className="btn btn--default btn--sm"
              disabled={busy}
              onClick={() => answer(false)}
            >
              Do not send
            </button>
          </>
        }
      />
    </div>
  );
}

/** The characters of a question that a row shows. The open detail has the full text. */
const QUESTION_START = 160;

/** DLC-FR-QZEB: what the remote agent asks, in the text of the row. */
export function AskedQuestion({ remote }: { remote: RemoteTask }) {
  const question = (remote.question ?? "").replace(/\s+/g, " ").trim();
  if (question === "") return null;
  const start = [...question].slice(0, QUESTION_START).join("");
  return (
    <span className="delegation__asks" data-testid="delegation-asks">
      . It asks: “{start}
      {start.length < question.length && "…"}”
    </span>
  );
}

/** DLC-FR-CTVA, DLC-FR-XSFT: the files that came back, and how many are not kept. */
export function ReturnedFiles({
  remote,
  onSave,
}: {
  remote: RemoteTask;
  onSave: (file: RemoteFile) => void;
}) {
  return (
    <>
      {remote.files.length > 0 && (
        <ul className="delegation__files delegation__files--returned" aria-label="Returned files">
          {remote.files.map((file) => (
            <li key={file.id} className="delegation__file">
              <span className="delegation__path">{file.name}</span>
              {file.size !== null && (
                <span className="delegation__size">{sizeText(file.size)}</span>
              )}
              {file.host && <span className="delegation__size">from {file.host}</span>}
              <button
                type="button"
                className="btn btn--default btn--sm"
                aria-label={`Save the file ${file.name}`}
                onClick={() => onSave(file)}
              >
                Save…
              </button>
            </li>
          ))}
        </ul>
      )}
      <NotKept notKept={remote.notKept} />
    </>
  );
}

/** DLC-FR-QZEB: the open detail of a remote row. */
export function RemoteDetail({
  task,
  remote,
}: {
  task: DelegatedTask;
  remote: RemoteTask;
}) {
  const sent = remote.messages.filter((message) => message.sentAt !== null);
  return (
    <>
      {task.state === "failed" && (
        <p className="delegation__reason">
          {(remote.cause && CAUSE_WORDS[remote.cause]) || "The remote task failed."}
        </p>
      )}
      {task.state === "failed" && remote.detail && (
        <pre className="delegation__result" data-testid="delegation-cause-detail">
          {remote.detail}
        </pre>
      )}
      <p className="delegation__label">
        Remote agent at <span className="delegation__path">{remote.destination}</span>
      </p>
      {sent.map((message, at) => (
        <div key={at} data-testid="delegation-sent">
          <p className="delegation__label">Sent</p>
          <pre className="delegation__brief">{message.brief}</pre>
          <SentFiles files={message.files} />
        </div>
      ))}
      {remote.question && (
        <>
          <p className="delegation__label">The remote agent asks</p>
          <pre className="delegation__result" data-testid="delegation-question">
            {remote.question}
          </pre>
        </>
      )}
      {task.result && (
        <>
          <p className="delegation__label">Result</p>
          <pre className="delegation__result" data-testid="delegation-result">
            {task.result}
          </pre>
        </>
      )}
    </>
  );
}
