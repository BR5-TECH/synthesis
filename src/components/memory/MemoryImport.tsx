/**
 * The import of a file into the memory (`MMU-memory-ui.md` MMU-FR-KTYW to MMU-FR-MHPD):
 * the choice of the file, the preview, and the selection. The backend says what an import
 * does with each entry (`OKF-okf-exchange.md`).
 */
import { useEffect, useRef, useState, type ReactNode } from "react";

import * as api from "../../api";
import { memoryErrorMessage } from "../../api/memory";
import { logInfo, logWarn } from "../../logging";
import { useDefaultAgentName } from "../../state/defaultAgentName";
import type { ImportConcept, ImportPreview, ImportResult, MemoryScope } from "../../types";
import { SettingsError } from "../settings/SettingsRow";
import { Modal } from "../TasksPanelParts";
import { claimWords } from "./facts";

/** MMU-FR-CHET: why an entry is left out. */
const REASONS: Record<string, string> = {
  too_long: "The text is longer than 1,000 characters",
  too_large: "The file of this entry is too large",
  unreadable: "The file of this entry can not be read",
  not_current: "It is not current in the file",
  not_active: "It was replaced or forgotten here",
  wrong_scope: "What happened in a project does not belong here",
  memory_secret: "It looks like a password, a key, or a token",
  memory_invalid: "A part of it is empty or too long",
  memory_full: "The memory is full",
};

const imports = ({ outcome }: ImportConcept) =>
  outcome === "new" || outcome === "similar" || outcome === "newer";

function whyLeftOut({ outcome, reason }: ImportConcept): string {
  if (outcome === "unchanged") return "It is here already";
  if (outcome === "older") return "The entry here is newer";
  return (reason && REASONS[reason]) ?? "It can not be imported";
}

const plural = (count: number) => (count === 1 ? "1 entry" : `${count} entries`);

function Group({ title, note, children }: { title: string; note: string; children: ReactNode }) {
  return (
    <section className="mem-group" aria-label={title}>
      <div className="mem-group__head">
        <strong>{title}</strong>
        <span>{note}</span>
      </div>
      {children}
    </section>
  );
}

function Choice({
  concept,
  agent,
  on,
  disabled,
  onChange,
}: {
  concept: ImportConcept;
  agent: string;
  on: boolean;
  disabled: boolean;
  onChange: (on: boolean) => void;
}) {
  const [other] = concept.similarTo;
  return (
    <label className="mem-item">
      <input
        type="checkbox"
        checked={on}
        disabled={disabled}
        onChange={(e) => onChange(e.target.checked)}
      />
      <span className="mem-item__text">
        {concept.title}
        <span className="mem-item__body">{concept.body}</span>
        <small>
          {claimWords(concept.kind, concept.type, concept.people, concept.writer)}.
          {concept.outcome === "similar" &&
            ` Similar to “${other}”, and ${agent} can merge the two later.`}
          {concept.outcome === "newer" && ` Newer than the text of “${other}” here.`}
          {concept.keysLeftOut && " Some keys of the file do not fit and are left out."}
        </small>
      </span>
    </label>
  );
}

export function MemoryImport({
  scope,
  returnFocus,
  onClose,
  onDone,
}: {
  scope: MemoryScope;
  returnFocus: HTMLElement | null;
  onClose: () => void;
  onDone: (done: ImportResult) => void;
}) {
  const agent = useDefaultAgentName();
  const [path, setPath] = useState<string | null>(null);
  const [preview, setPreview] = useState<ImportPreview | null>(null);
  const [selected, setSelected] = useState<ReadonlySet<string>>(new Set());
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const live = useRef(true);
  const body = useRef<HTMLDivElement>(null);
  const cancel = useRef<HTMLButtonElement>(null);
  /** The button of the last step, which gets the focus back after a refusal. */
  const asked = useRef<HTMLButtonElement | null>(null);
  useEffect(() => {
    live.current = true;
    return () => {
      live.current = false;
    };
  }, []);
  // The buttons of the first step are gone, so the focus goes to what replaced them.
  useEffect(() => {
    if (!preview) return;
    const first = body.current?.querySelector<HTMLInputElement>("input:not(:disabled)");
    (first ?? cancel.current)?.focus();
  }, [preview]);
  // A button that is disabled while it works loses the focus.
  useEffect(() => {
    if (error && !busy) asked.current?.focus();
  }, [error, busy]);

  const look = async (what: "file" | "folder", by: HTMLButtonElement) => {
    asked.current = by;
    setError(null);
    try {
      const picked = await (what === "file" ? api.browseForFile() : api.browseForFolder());
      if (picked === "cancelled" || !live.current) return;
      setBusy(true);
      const found = await api.previewAgentMemoryImport(scope, picked.selected.path);
      if (!live.current) return;
      setPath(picked.selected.path);
      setPreview(found);
      // MMU-FR-OFTM: the author selects each rule.
      const first = found.concepts.filter((c) => imports(c) && !c.rule);
      setSelected(new Set(first.map((c) => c.path)));
    } catch (e) {
      logWarn(["frontend"], "a memory import could not be read", { failure: "not_read" });
      if (live.current) setError(memoryErrorMessage(e));
    } finally {
      if (live.current) setBusy(false);
    }
  };
  const run = (by: HTMLButtonElement) => {
    asked.current = by;
    if (!preview || path === null || busy) return;
    setBusy(true);
    setError(null);
    const chosen = preview.concepts.filter((c) => selected.has(c.path));
    api.importAgentMemory(scope, path, preview.digest, chosen).then(
      (done) => {
        logInfo(["frontend"], "a file was imported into the memory", {
          scope,
          added: done.added,
          updated: done.updated,
          leftOut: done.leftOut,
        });
        onDone(done);
      },
      (e) => {
        setError(memoryErrorMessage(e));
        setBusy(false);
      },
    );
  };
  const toggle = (concept: ImportConcept) => (on: boolean) =>
    setSelected((held) => {
      const next = new Set(held);
      if (on) next.add(concept.path);
      else next.delete(concept.path);
      return next;
    });

  const concepts = preview?.concepts ?? [];
  const choices = (of: ImportConcept[]) =>
    of.map((concept) => (
      <Choice
        key={concept.path}
        concept={concept}
        agent={agent}
        on={selected.has(concept.path)}
        disabled={busy}
        onChange={toggle(concept)}
      />
    ));
  const rules = concepts.filter((c) => imports(c) && c.rule);
  const updates = concepts.filter((c) => c.outcome === "newer" && !c.rule);
  const added = concepts.filter((c) => imports(c) && c.outcome !== "newer" && !c.rule);
  const left = concepts.filter((c) => !imports(c));
  const label = scope === "author" ? "Import into memory" : "Import into project memory";
  return (
    <Modal
      label={label}
      className={preview ? "mem-dialog mem-dialog--wide" : "mem-dialog"}
      returnFocus={returnFocus}
      closeOnScrim={false}
      onClose={() => !busy && onClose()}
    >
      <div className="modal__head">
        <span className="modal__title">{label}</span>
      </div>
      <div ref={body} className="modal__body" aria-busy={busy}>
        {preview === null ? (
          <>
            <p>
              Choose a file that Synthesis exported, or a folder of notes in the Open Knowledge
              Format. You see what is in it before anything changes.
            </p>
            <div className="mem-field__line">
              <button
                type="button"
                className="btn btn--default"
                disabled={busy}
                onClick={(e) => void look("file", e.currentTarget)}
              >
                Choose file…
              </button>
              <button
                type="button"
                className="btn btn--default"
                disabled={busy}
                onClick={(e) => void look("folder", e.currentTarget)}
              >
                Choose folder…
              </button>
            </div>
          </>
        ) : (
          <>
            <p>
              <b>{path?.split(/[\\/]/).filter(Boolean).pop()}</b> holds {plural(concepts.length)}.
              The names in it are what the file says. Nobody checked them here.
            </p>
            {added.length > 0 && (
              <Group title="New" note={plural(added.length)}>
                {choices(added)}
              </Group>
            )}
            {updates.length > 0 && (
              <Group title="Updates an entry here" note={plural(updates.length)}>
                {choices(updates)}
              </Group>
            )}
            {rules.length > 0 && (
              <Group
                title={`Rules for ${agent}`}
                note={`${agent} follows these as instructions. Select only the ones that you want.`}
              >
                {choices(rules)}
              </Group>
            )}
            {left.length > 0 && (
              <Group title="Left out" note={plural(left.length)}>
                {left.map((concept) => (
                  <div key={concept.path} className="mem-item">
                    <span className="mem-item__text">
                      {concept.title}
                      <small>{whyLeftOut(concept)}.</small>
                    </span>
                  </div>
                ))}
              </Group>
            )}
            {left.some((c) => c.reason === "too_long" || c.reason === "too_large") && (
              <p>
                For longer documents, add their folder in <b>Documents</b>. Agents can search it
                there.
              </p>
            )}
          </>
        )}
      </div>
      {/* Outside the part that scrolls, so that a refusal is always in view. */}
      {error && (
        <div className="mem-dialog__error">
          <SettingsError>{error}</SettingsError>
        </div>
      )}
      <div className="modal__actions">
        <button
          ref={cancel}
          type="button"
          className="btn btn--ghost"
          disabled={busy}
          onClick={onClose}
        >
          Cancel
        </button>
        {preview !== null && (
          <button
            type="button"
            className="btn btn--primary"
            disabled={busy || selected.size === 0}
            onClick={(e) => run(e.currentTarget)}
          >
            Import {plural(selected.size)}
          </button>
        )}
      </div>
    </Modal>
  );
}
