/**
 * The headings of the HLD outline (`HLE-hld-editor.md` HLE-FR-WXMB,
 * HLE-FR-PNUW, HLE-FR-UTAO, HLE-FR-MKCV): the headings of the open file from
 * its buffer, and the HLD tree where the project has several HLD files.
 */
import { useState, useSyncExternalStore } from "react";

import type { HldFile } from "../../../types";
import { plainHeadingText } from "../outline";
import { fileName, leadingId } from "./hldModel";
import { PartMenu } from "./PartMenu";
import type { HldEditor } from "./useHldEditor";

interface HeadingRow {
  level: number;
  text: string;
  /** The name of the part of the heading, or null. */
  part: string | null;
  open: () => void;
}

/** A heading text, with the requirement ID that starts it set apart. */
function HeadingText({ text }: { text: string }) {
  const id = leadingId(text);
  if (!id || !text.startsWith(id)) return <>{text}</>;
  return (
    <>
      <span className="hld-outline__id">{id}</span>
      {text.slice(id.length)}
    </>
  );
}

function Rows({ hld, path, rows }: { hld: HldEditor; path: string; rows: HeadingRow[] }) {
  if (rows.length === 0) return <p className="hld-outline__empty">No headings</p>;
  return (
    <ul className="hld-outline__list" aria-label={`Headings of ${fileName(path)}`}>
      {rows.map((row, i) => {
        const selected = path === hld.path && row.part !== null && row.part === hld.selected;
        return (
          <li key={`${i}:${row.text}`} className="hld-outline__row" data-selected={selected ? "true" : undefined}>
            <button
              type="button"
              className="hld-outline__main"
              data-level={row.level}
              style={{ paddingLeft: `calc(var(--sp-2) + ${(row.level - 1) * 12}px)` }}
              aria-current={selected ? "true" : undefined}
              title={row.text}
              onClick={row.open}
            >
              <HeadingText text={row.text} />
            </button>
            <PartMenu hld={hld} path={path} part={row.part} heading={row.text} />
          </li>
        );
      })}
    </ul>
  );
}

/** The headings of the open file, which follow each edit. */
function OpenHeadings({ hld }: { hld: HldEditor }) {
  const entries = useSyncExternalStore(hld.headings.subscribe, hld.headings.getSnapshot);
  const ranges = hld.ranges();
  const rows = entries
    // EDT-FR-QWZN: a heading with no text is not listed.
    .filter((entry) => entry.text.trim() !== "")
    .map((entry) => {
      const at = entry.target.kind === "rich" ? entry.target.pos : entry.target.offset;
      const part = ranges.find((r) => r.start === at)?.key ?? null;
      return {
        level: entry.level,
        text: entry.text,
        part,
        open: () => {
          hld.headings.reveal(entry);
          hld.select(part);
        },
      };
    });
  return <Rows hld={hld} path={hld.path} rows={rows} />;
}

/** The headings of a file that is not open, from the index. */
function IndexedHeadings({ hld, file }: { hld: HldEditor; file: HldFile }) {
  const rows = file.parts.flatMap((part) => {
    if (part.level === null) return [];
    const title = plainHeadingText(part.title);
    const id = part.requirementId;
    return [
      {
        level: part.level,
        text: id && id !== title ? `${id} ${title}` : title,
        part: part.key,
        open: () => hld.activate(file.path, part.key),
      },
    ];
  });
  return <Rows hld={hld} path={file.path} rows={rows} />;
}

/** HLE-FR-UTAO: one node of the HLD tree. The node of the open file is expanded. */
function TreeNode({ hld, file }: { hld: HldEditor; file: HldFile }) {
  const here = file.path === hld.path;
  const [open, setOpen] = useState(here);
  return (
    <li className="hld-tree__node">
      <button
        type="button"
        className="hld-tree__head"
        title={file.path}
        aria-expanded={open}
        onClick={() => setOpen((o) => !o)}
      >
        <span className="hld-tree__caret" aria-hidden="true">
          {open ? "▾" : "▸"}
        </span>
        <span className="hld-tree__name">{fileName(file.path)}</span>
        {file.component && <span className="hld-tree__component">{file.component}</span>}
      </button>
      {open && (here ? <OpenHeadings hld={hld} /> : <IndexedHeadings hld={hld} file={file} />)}
    </li>
  );
}

export function HldHeadings({ hld }: { hld: HldEditor }) {
  const files = hld.index.files;
  if (files.length < 2) return <OpenHeadings hld={hld} />;
  return (
    <ul className="hld-tree" aria-label="HLD files">
      {files.map((file) => (
        <TreeNode key={`${file.path}:${file.path === hld.path}`} hld={hld} file={file} />
      ))}
    </ul>
  );
}
