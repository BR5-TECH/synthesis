/**
 * What is known of an answer beside its text: the memory entries that it rests on
 * (`MMU-memory-ui.md` MMU-FR-XWVQ, MMU-FR-TMNT), and its tokens
 * (`DDS-draft-discussion.md` DDS-FR-CPHW). Both stay out of the way until the author
 * points at the message.
 */
import { useEffect, useId, useState } from "react";

import { openSettingsWindow } from "../../api";
import { listAgentMemory, memoryErrorMessage, retireAgentMemoryEntry } from "../../api/memory";
import { logInfo, logWarn } from "../../logging";
import { formatSectionAddress } from "../../settingsWindow";
import { useDefaultAgentName } from "../../state/defaultAgentName";
import type { AnswerUsage, Comment, MemoryEntry } from "../../types";
import { Icon } from "../icons";
import { MEMORY_KINDS } from "../memoryKinds";
import { useThreadMenu } from "./useThreadMenu";

/** MMU-FR-PSDP. */
export function openMemoryEntry(entry: Pick<MemoryEntry, "id" | "scope">): void {
  const group = entry.scope === "author" ? "global" : "project";
  openSettingsWindow(formatSectionAddress(group, "memory", entry.id)).catch((error) =>
    logWarn(["frontend"], "Settings window could not be opened", { error: String(error) }),
  );
}

const NUMBER = new Intl.NumberFormat("en");

/** `Read 36,900 tokens, 97% from the cache. Wrote 412.` */
export function usageWords(usages: readonly AnswerUsage[]): string {
  const sum = (of: (usage: AnswerUsage) => number) => usages.reduce((total, usage) => total + of(usage), 0);
  const input = sum((u) => u.input);
  const cached = input > 0 ? Math.floor((100 * sum((u) => u.cachedInput)) / input) : 0;
  return `Read ${NUMBER.format(input)} tokens, ${cached}% from the cache. Wrote ${NUMBER.format(sum((u) => u.output))}.`;
}

/** DDS-FR-CPHW: the action **More** of an answer with token counts. */
function MoreAboutAnswer({ usages }: { usages: readonly AnswerUsage[] }) {
  const menu = useThreadMenu();
  const id = useId();
  return (
    <span className="answer-more">
      <button
        type="button"
        className="btn btn--ghost btn--icon-xs dds-message__action comment-card__menu-button"
        aria-label="More about this answer"
        title="More"
        aria-expanded={menu.open}
        aria-controls={menu.open ? id : undefined}
        onClick={menu.toggle}
      >
        <Icon.More size={12} />
      </button>
      {menu.open && (
        <span id={id} className="comment-card__menu answer-more__box" role="status" data-surface-open="true">
          {usageWords(usages)}
        </span>
      )}
    </span>
  );
}

type Row = { entry: MemoryEntry; forgotten: boolean; error: string | null };

/** The entries of an answer, read when the author opens the list. */
function UsedEntries({ ids, id }: { ids: readonly string[]; id: string }) {
  const agent = useDefaultAgentName();
  const [rows, setRows] = useState<ReadonlyMap<string, Row> | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    // An entry can be replaced or forgotten since then, so each status is read.
    Promise.all([listAgentMemory("author", null, ""), listAgentMemory("project", null, "")]).then(
      (lists) => {
        if (!live) return;
        const entries = lists.flat().map(({ entry }) => entry);
        setRows(new Map(entries.map((entry) => [entry.id, { entry, forgotten: entry.status !== "active", error: null }])));
      },
      (reason) => live && setError(memoryErrorMessage(reason)),
    );
    return () => {
      live = false;
    };
  }, []);
  const change = (row: Row) => setRows((held) => new Map(held ?? []).set(row.entry.id, row));
  const forget = (row: Row) =>
    void retireAgentMemoryEntry(row.entry.scope, row.entry.id).then(
      () => {
        logInfo(["frontend"], "a memory entry was forgotten", { scope: row.entry.scope });
        change({ ...row, forgotten: true, error: null });
      },
      (reason) => change({ ...row, error: memoryErrorMessage(reason) }),
    );
  if (error) {
    return (
      <p id={id} className="used-memories__note" role="alert">
        {error}
      </p>
    );
  }
  return (
    <ul id={id} className="used-memories" aria-label={`What ${agent} remembered for this answer`} aria-busy={rows === null}>
      {rows !== null &&
        ids.map((entryId) => {
          const row = rows.get(entryId);
          if (!row) return <li key={entryId}>This entry is not in the memory any more.</li>;
          const { entry } = row;
          return (
            <li key={entryId}>
              <span className="used-memories__kind">{MEMORY_KINDS[entry.kind]}</span>
              <span className="used-memories__text">
                <strong>{entry.title}</strong>
                <span>{row.forgotten ? `${agent} does not use it any more.` : entry.body}</span>
                {row.error && <span role="alert">{row.error}</span>}
              </span>
              {!row.forgotten && (
                <span className="used-memories__actions">
                  <button type="button" className="btn btn--ghost btn--sm" aria-label={`Edit ${entry.title}`} onClick={() => openMemoryEntry(entry)}>
                    Edit
                  </button>
                  <button type="button" className="btn btn--ghost btn--sm" aria-label={`Forget ${entry.title}`} onClick={() => forget(row)}>
                    Forget
                  </button>
                </span>
              )}
            </li>
          );
        })}
    </ul>
  );
}

/**
 * The controls for the head of a message, and the list that one of them opens. A block
 * of more messages by one agent has one head, so it speaks for all of them.
 */
export function useAnswerFacts(comments: readonly Comment[]): { controls: React.ReactNode; panel: React.ReactNode } {
  const [open, setOpen] = useState(false);
  const id = useId();
  const usages = comments.flatMap((c) => (c.facts?.usage ? [c.facts.usage] : []));
  const used = [...new Set(comments.flatMap((c) => c.facts?.usedMemory ?? []))];
  return {
    controls: (
      <>
        {used.length > 0 && (
          <button
            type="button"
            className="btn btn--ghost btn--sm used-memories__control"
            aria-expanded={open}
            aria-controls={open ? id : undefined}
            onClick={() => setOpen((now) => !now)}
          >
            {used.length === 1 ? "Used 1 memory" : `Used ${used.length} memories`}
          </button>
        )}
        {usages.length > 0 && <MoreAboutAnswer usages={usages} />}
      </>
    ),
    panel: open && used.length > 0 ? <UsedEntries ids={used} id={id} /> : null,
  };
}
