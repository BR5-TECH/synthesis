/**
 * The dialog that converts a project with HLD feature IDs
 * (`HCD-hld-conversion-dialog.md`). It shows what the conversion takes each ID
 * as, what changes, and what stays. Nothing changes before the author
 * confirms.
 */
import { useCallback, useEffect, useRef, useState } from "react";

import * as api from "../../../api";
import { logInfo, logWarn } from "../../../logging";
import { factoryErrorCode, factoryErrorMessage } from "../../../state/factoryErrors";
import { runMainBranchWrite, WRITE_CANCELLED } from "../../../state/mainBranchWrite";
import type { HldConversion, HldConversionResult, HldIdChoice, HldIdKind } from "../../../types";
import { asWriteRefusal, originalRefusal } from "../../Factory/tabs/mergeFlow";
import { Modal } from "../../TasksPanelParts";

const TITLE = "Convert HLD IDs";
/** HLC-FR-TFGS: why an ID cannot be converted, in words. */
const REASONS: Record<HldConversion["unconverted"][number]["reason"], string> = {
  no_title: "no title",
  name_taken: "no unique name",
  not_written: "a ticket or a specification was not written",
};
/** An old link line holds IDs alone (HLI-FR-HVRC). */
const ID_LIST = /^[A-Z][A-Za-z0-9]*[-.][\w.-]*(\s*,\s*[\w.-]+)*$/;

const oldLine = (entry: string) => (ID_LIST.test(entry) ? `HLD: ${entry}` : `From the HLD: ${entry}`);
const ticketRef = (itemId: string) => /^issue-(\d+)$/.exec(itemId)?.[1].replace(/^/, "#") ?? itemId;
const counted = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;

function Unconverted({ list }: { list: HldConversion["unconverted"] }) {
  if (list.length === 0) return null;
  return (
    <section aria-label="IDs that stay">
      <h3 className="hld-convert__head">These IDs stay</h3>
      <ul className="hld-convert__list">
        {list.map((u) => (
          <li key={u.id}>
            <code>{u.id}</code> ({REASONS[u.reason] ?? u.reason})
          </li>
        ))}
      </ul>
    </section>
  );
}

function Preview({
  preview,
  cleared,
  busy,
  onChoose,
  onClear,
}: {
  preview: HldConversion;
  cleared: ReadonlySet<string>;
  busy: boolean;
  onChoose: (id: string, kind: HldIdKind) => void;
  onClear: (id: string, clear: boolean) => void;
}) {
  const changes = [
    counted(preview.tickets.length, "ticket"),
    counted(preview.specifications.length, "specification"),
    counted(preview.hldFiles.length, "HLD file"),
  ].join(" · ");
  return (
    <>
      <ul className="hld-convert__ids" aria-label="HLD IDs">
        {preview.ids.map((entry) => (
          <li key={entry.id} className="hld-convert__row">
            <code className="hld-convert__id">{entry.id}</code>
            <span className="hld-convert__title" title={entry.path}>
              {entry.title}
            </span>
            <select
              className="input hld-convert__kind"
              aria-label={`Kind of ${entry.id}`}
              value={entry.kind}
              disabled={busy}
              onChange={(e) => onChoose(entry.id, e.target.value as HldIdKind)}
            >
              <option value="feature">Feature</option>
              <option value="requirement">Requirement</option>
            </select>
          </li>
        ))}
      </ul>
      <p className="hld-convert__counts">Changes: {changes}</p>
      {preview.tickets.length > 0 && (
        <ul className="hld-convert__list" aria-label="Link lines of the tickets">
          {preview.tickets.map((t) => (
            <li key={t.itemId} className="hld-convert__ticket">
              <span className="hld-convert__ticket-name">
                {ticketRef(t.itemId)} {t.name}
              </span>
              <span className="hld-convert__before">{t.before.map(oldLine).join(" · ") || "No link line"}</span>
              <span aria-hidden="true">→</span>
              <span className="hld-convert__after">
                {t.after.map((e) => `From the HLD: ${e}`).join(" · ") || "No link line"}
              </span>
            </li>
          ))}
        </ul>
      )}
      {preview.noTicket.length > 0 && (
        <fieldset className="hld-convert__no-ticket" disabled={busy}>
          <legend className="hld-convert__head">Need no ticket</legend>
          <p className="fac-dialog__lead">A part that you clear shows as a gap</p>
          {preview.noTicket.map((p) => (
            <label key={p.id} className="hld-convert__check">
              <input type="checkbox" checked={!cleared.has(p.id)} onChange={(e) => onClear(p.id, !e.target.checked)} />
              <span>{p.name}</span>
              <code>{p.id}</code>
            </label>
          ))}
        </fieldset>
      )}
      <Unconverted list={preview.unconverted} />
    </>
  );
}

function Result({ result }: { result: HldConversionResult }) {
  return (
    <>
      <p role="status">
        Written: {counted(result.tickets, "ticket")}, {counted(result.specifications, "specification")},{" "}
        {counted(result.hldFiles, "HLD file")}.
      </p>
      {result.failures.length > 0 && (
        <section aria-label="Failures">
          <h3 className="hld-convert__head">Not written</h3>
          <ul className="hld-convert__list">
            {result.failures.map((f) => (
              <li key={f.target}>
                <code>{f.target}</code>: {f.reason}
              </li>
            ))}
          </ul>
        </section>
      )}
      <Unconverted list={result.unconverted} />
    </>
  );
}

export function HldConversionDialog({ onClose }: { onClose: () => void }) {
  const [choices, setChoices] = useState<HldIdChoice[]>([]);
  const [preview, setPreview] = useState<HldConversion | null>(null);
  const [cleared, setCleared] = useState<ReadonlySet<string>>(new Set());
  const [reading, setReading] = useState(true);
  const [applying, setApplying] = useState(false);
  const [refusal, setRefusal] = useState<string | null>(null);
  const [result, setResult] = useState<HldConversionResult | null>(null);
  const sequence = useRef(0);
  const running = useRef(false);

  const read = useCallback(async (next: HldIdChoice[], keepRefusal = false) => {
    const asked = ++sequence.current;
    setReading(true);
    if (!keepRefusal) setRefusal(null);
    try {
      const found = await api.previewHldConversion(next);
      if (asked !== sequence.current) return;
      setPreview(found);
    } catch (error) {
      if (asked !== sequence.current) return;
      logWarn(["frontend"], "hld conversion preview refused", { code: factoryErrorCode(error) });
      setPreview(null);
      setRefusal(factoryErrorMessage(error));
    }
    setReading(false);
  }, []);

  useEffect(() => {
    void read([]);
    return () => {
      sequence.current += 1;
    };
  }, [read]);

  const choose = (id: string, kind: HldIdKind) => {
    const next = [...choices.filter((c) => c.id !== id), { id, kind }];
    setChoices(next);
    void read(next);
  };
  const clear = (id: string, off: boolean) =>
    setCleared((held) => {
      const next = new Set(held);
      if (off) next.add(id);
      else next.delete(id);
      return next;
    });

  const convert = async () => {
    if (!preview || reading || running.current) return;
    running.current = true;
    setApplying(true);
    setRefusal(null);
    const rejected = preview.noTicket.filter((p) => cleared.has(p.id)).map((p) => p.id);
    const invoke = () =>
      api.applyHldConversion(choices, rejected, preview.basis).catch((e: unknown) => Promise.reject(asWriteRefusal(e)));
    try {
      const done = await runMainBranchWrite("edit_file", invoke);
      if (done !== WRITE_CANCELLED) {
        logInfo(["frontend"], "hld conversion applied", { tickets: done.tickets, failures: done.failures.length });
        setResult(done);
      }
    } catch (error) {
      const refused = originalRefusal(error);
      const code = factoryErrorCode(refused);
      logWarn(["frontend"], "hld conversion refused", { code });
      setRefusal(factoryErrorMessage(refused));
      // HCD-FR-EAWF: the project changed, so the author reads it again.
      if (code === "conversion_changed") void read(choices, true);
    }
    running.current = false;
    setApplying(false);
  };

  // HCD-FR-RNLO: while the apply runs, the dialog takes no other action.
  const close = () => {
    if (!running.current) onClose();
  };

  return (
    <Modal label={TITLE} onClose={close} closeOnScrim={false} className="hld-convert">
      <div className="modal__head">
        <h2 className="modal__title">{TITLE}</h2>
      </div>
      <div className="modal__body fac-dialog hld-convert__body">
        {result ? (
          <Result result={result} />
        ) : (
          preview && <Preview preview={preview} cleared={cleared} busy={applying} onChoose={choose} onClear={clear} />
        )}
        {!result && reading && <p role="status">Reading the project…</p>}
        {applying && <p role="status">Converting…</p>}
        {refusal && (
          <p className="fac-dialog__error" role="alert">
            {refusal}
          </p>
        )}
      </div>
      <div className="modal__actions">
        {result ? (
          <button type="button" className="btn btn--primary" onClick={onClose}>
            Close
          </button>
        ) : (
          <>
            <button type="button" className="btn" onClick={close} disabled={applying}>
              Cancel
            </button>
            <button
              type="button"
              className="btn btn--primary"
              onClick={() => void convert()}
              disabled={!preview || preview.ids.length === 0 || reading || applying}
            >
              Convert
            </button>
          </>
        )}
      </div>
    </Modal>
  );
}
