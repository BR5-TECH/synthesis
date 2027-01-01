/**
 * The Outline view of the HLD panel (`HPN-hld-panel.md` HPN-FR-UTAO,
 * HPN-FR-XROK, HPN-FR-WXMB, HPN-FR-MKCV, HPN-FR-PYVQ): the documents of the
 * HLD with their headings.
 */
import { openHldFile } from "../../state/factoryTabs";
import { setHldDocumentExpanded } from "../../state/hldPanel";
import type { ActiveHldEditor } from "../Editor/hld/activeHldEditor";
import type { HldProject } from "../Editor/hld/useHldProject";
import type { OutlineEntry } from "../Editor/outline";
import { Icon } from "../icons";
import { filteredRows, idAndText, type HeadingRow, type HldDocument, type ShownRow } from "./outlineModel";
import { PanelList, PanelMessage } from "./PanelBody";
import { PartMenu } from "./PartMenu";

/** One step of the indent, in pixels, as in the tree of the Project panel. */
const STEP = 14;
/** Where the text of a heading below a document row starts: one step right of the name. */
const UNDER_DOCUMENT = 36;
/** Where the text of a row with no caret before it starts. */
const ALONE = 8;

/** HPN-FR-MKCV: go to a heading, or to the document where `row` is null. */
function goTo(active: ActiveHldEditor | null, path: string, row: HeadingRow | null): void {
  if (active?.path === path && row?.entry) {
    active.headings.reveal(row.entry);
    active.select(row.part);
    return;
  }
  openHldFile(path, row?.part ? { featureId: row.part } : {});
}

function RowText({ text }: { text: string }) {
  const { id, rest } = idAndText(text);
  return (
    <>
      {id && <span className="hld-panel__id">{id}</span>}
      {rest}
    </>
  );
}

function HeadingItem({
  project,
  active,
  path,
  row,
  indent,
  marked,
}: {
  project: HldProject;
  active: ActiveHldEditor | null;
  path: string;
  row: ShownRow;
  indent: number;
  marked: boolean;
}) {
  return (
    <li className="tree-row hld-panel__row" data-selected={marked}>
      <button
        type="button"
        className={`hld-panel__main${row.muted ? " hld-panel__main--muted" : ""}`}
        data-level={row.level}
        style={{ paddingLeft: indent }}
        aria-current={marked ? "true" : undefined}
        title={row.text}
        onClick={() => goTo(active, path, row)}
      >
        <RowText text={row.text} />
      </button>
      <PartMenu project={project} path={path} part={row.part} heading={row.text} />
    </li>
  );
}

/** HPN-FR-SWGZ: a file of the settings that does not exist. */
function MissingRow({ doc }: { doc: HldDocument }) {
  return (
    <li className="tree-row hld-panel__row hld-panel__row--off" title={doc.path} style={{ paddingLeft: ALONE }}>
      <span className="tree-row__name">{doc.name}</span>
      <span className="tree-row__meta">not found</span>
    </li>
  );
}

export function OutlineView({
  project,
  active,
  documents,
  marked,
  expanded,
  needle,
}: {
  project: HldProject;
  active: ActiveHldEditor | null;
  documents: readonly HldDocument[];
  /** HPN-FR-ZHWE: the marked heading of the active Editor tab. */
  marked: OutlineEntry | null;
  expanded: ReadonlyMap<string, boolean>;
  needle: string;
}) {
  const many = documents.length > 1;
  const shown = documents.flatMap((doc) => {
    // HPN-FR-XROK: the title is the document row, and does not stand a second time.
    const rows = filteredRows(many ? doc.rows.filter((row) => row !== doc.title) : doc.rows, needle);
    const named = needle === "" || doc.name.toLowerCase().includes(needle);
    return named || rows.length > 0 ? [{ doc, rows }] : [];
  });
  if (shown.length === 0) return <PanelMessage>No heading matches this filter.</PanelMessage>;

  const headings = (doc: HldDocument, rows: readonly ShownRow[]) =>
    rows.length === 0 && needle === "" ? (
      <li className="hld-panel__note" style={{ paddingLeft: many ? UNDER_DOCUMENT : ALONE }}>
        No headings
      </li>
    ) : (
      rows.map((row, i) => (
        <HeadingItem
          key={`${i}:${row.text}`}
          project={project}
          active={active}
          path={doc.path}
          row={row}
          indent={many ? UNDER_DOCUMENT + Math.max(0, row.level - 2) * STEP : ALONE + (row.level - 1) * STEP}
          marked={marked !== null && row.entry === marked}
        />
      ))
    );

  if (!many) {
    const { doc, rows } = shown[0];
    if (doc.missing) {
      return (
        <PanelList>
          <ul className="hld-panel__list" aria-label="HLD documents">
            <MissingRow doc={doc} />
          </ul>
        </PanelList>
      );
    }
    return (
      <PanelList>
        <ul className="hld-panel__list" aria-label={`Headings of ${doc.name}`}>
          {/* HPN-FR-TFYM: a document with no title still has a row that opens it. */}
          {doc.title === null && (
            <li className="tree-row hld-panel__row">
              <button type="button" className="hld-panel__main" style={{ paddingLeft: ALONE }} title={doc.path} onClick={() => goTo(active, doc.path, null)}>
                {doc.name}
              </button>
            </li>
          )}
          {headings(doc, rows)}
        </ul>
      </PanelList>
    );
  }

  return (
    <PanelList>
      <ul className="hld-panel__list" aria-label="HLD documents">
        {shown.map(({ doc, rows }) => {
          if (doc.missing) return <MissingRow key={doc.path} doc={doc} />;
          const open = needle !== "" ? rows.length > 0 : (expanded.get(doc.path) ?? false);
          const label = `Headings of ${doc.ambiguous ? doc.path : doc.name}`;
          const titleMarked = marked !== null && doc.title?.entry === marked;
          return (
            <li key={doc.path}>
              <div className="tree-row hld-panel__row hld-panel__row--document" data-selected={titleMarked}>
                <button
                  type="button"
                  className="hld-panel__caret"
                  aria-expanded={open}
                  aria-label={label}
                  // HPN-FR-PYVQ: a filter decides what is expanded.
                  disabled={needle !== ""}
                  onClick={() => setHldDocumentExpanded(doc.path, !open)}
                >
                  {open ? <Icon.Caret size={12} /> : <Icon.CaretRight size={12} />}
                </button>
                <button
                  type="button"
                  className="hld-panel__main"
                  aria-current={titleMarked ? "true" : undefined}
                  title={doc.path}
                  onClick={() => goTo(active, doc.path, doc.title)}
                >
                  <RowText text={doc.name} />
                  {doc.ambiguous && (
                    <>
                      {" "}
                      <span className="hld-panel__path">{doc.path}</span>
                    </>
                  )}
                </button>
                {doc.title && <PartMenu project={project} path={doc.path} part={doc.title.part} heading={doc.name} />}
              </div>
              {open && (
                <ul className="hld-panel__list" aria-label={label}>
                  {headings(doc, rows)}
                </ul>
              )}
            </li>
          );
        })}
      </ul>
    </PanelList>
  );
}
