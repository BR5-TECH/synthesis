/**
 * The full feature view (`RMP-roadmap-proposal.md` RMP-FR-EHXP through
 * RMP-FR-DNBG, RMP-FR-WOTA): the header with the decision state and the
 * position, a leading outline, the text of the feature as typeset Markdown
 * with its Gherkin scenarios, a discussion column, and a decision bar.
 *
 * The same view shows over the content of the roadmap proposal tab and in a
 * feature tab. The decisions are the caller's: it gives the actions of the bar.
 * In a feature tab the outline and the discussion column are resizable, and
 * the discussion column can be hidden (RMP-FR-OZFI, RMP-FR-DTUN).
 */
import { useEffect, useRef, type ReactNode } from "react";

import { renderCodeFence } from "../CodeFence";
import { Splitter } from "../DraftDiscussion/Splitter";
import { gridTemplate, type SplitRatio } from "../DraftDiscussion/ratio";
import { OutlineSeparator } from "./OutlineSeparator";
import { DocumentCodeContext, DocumentMarkdown } from "../DocumentViewer/DocumentMarkdown";
import { BodyDiffView } from "../MapPlanProposal/BodyDiff";
import type { MapPlanRow } from "../../types";
import type { FeatureDoc, TextPart } from "./featureBody";
import { STATE_TONE, type CardState } from "./roadmapModel";

/** What the view shows of one feature. */
export interface FeatureSubject {
  state: CardState | "in plan";
  label: string;
  name: string;
  /** RMP-FR-EHXP: `@<agent> · <milestone> · after <item> · cites <IDs>`. */
  meta: string;
  doc: FeatureDoc;
  /** RMP-FR-UUAH: where the stories live: a file path, `issue body`, or `this proposal`. */
  place: string;
  /** RMP-FR-NAZM: the body before an update of the agent, against the body now. */
  update?: { before: string; after: string } | null;
}

/** RMP-FR-OZFI / RMP-FR-DTUN: the resizable columns of a feature tab. */
export interface FeatureTabLayout {
  outlineWidth: number;
  onOutlineWidth: (width: number) => void;
  split: {
    view: { ratio: SplitRatio; hidden: boolean };
    splitRef: React.RefObject<HTMLDivElement | null>;
    setRatio: (ratio: SplitRatio) => void;
  };
  /** RMP-FR-YUBK: what shows over the text, such as the review sheet of a plan proposal. */
  layer?: ReactNode;
}

/** RMP-FR-NTCR: one entry of the **Change requests** group of the outline. */
export interface ChangeRequestEntry {
  key: string;
  title: string;
  /** The mark of the entry, such as `no task yet`. */
  mark: string | null;
}

export interface ScenarioRef {
  story: string | null;
  index: number;
}

function Parts({
  parts,
  story,
  selected,
  onSelect,
}: {
  parts: readonly TextPart[];
  story: string | null;
  selected: number | null;
  onSelect: (ref: ScenarioRef) => void;
}) {
  return (
    <>
      {parts.map((part, i) =>
        part.kind === "markdown" ? (
          <DocumentMarkdown key={i} text={part.text} />
        ) : (
          <div key={i} className="rmp-scenario">
            <div
              className="rmp-scenario__box"
              role="button"
              tabIndex={0}
              aria-pressed={selected === part.index}
              aria-label={`Scenario: ${part.title}`}
              data-selected={selected === part.index ? "true" : undefined}
              onClick={() => onSelect({ story, index: part.index })}
              onKeyDown={(e) => {
                if (e.key === "Enter" || e.key === " ") {
                  e.preventDefault();
                  onSelect({ story, index: part.index });
                }
              }}
            >
              {renderCodeFence(part.text, "gherkin")}
            </div>
            {/* RMP-FR-ZBFI: the selected scenario goes with the next message. */}
            {selected === part.index && <p className="rmp-scenario__mark">Selected · in the discussion</p>}
          </div>
        ),
      )}
    </>
  );
}

/** The parts of the overlay that take the focus with Tab. */
const FOCUSABLE =
  'button:not([disabled]), input:not([disabled]), textarea:not([disabled]), select:not([disabled]), [href], [tabindex]:not([tabindex="-1"])';

/** The anchor id of an outline entry. */
const anchor = (prefix: string, key: string) => `${prefix}-${key.replace(/[^\w-]/g, "_")}`;

export function FeatureView({
  subject,
  position,
  overlay,
  selectedScenario,
  onSelectScenario,
  onNext,
  onPrevious,
  onClose,
  onOpenAsTab,
  actions,
  barLine,
  editing,
  discussion,
  layout,
  changeRequests,
  coverage,
  packaged,
}: {
  subject: FeatureSubject | null;
  /** RMP-FR-EHXP: `N of M` among the cards of the tab, or null. */
  position: string | null;
  overlay: boolean;
  selectedScenario: number | null;
  onSelectScenario: (ref: ScenarioRef) => void;
  onNext?: () => void;
  onPrevious?: () => void;
  onClose?: () => void;
  onOpenAsTab?: () => void;
  /** RMP-FR-IHMA / RMP-FR-WOTA: the actions of the decision bar. */
  actions: ReactNode;
  barLine: string | null;
  /** RMP-FR-EEOU: the editor of the body, while the stories are edited. */
  editing?: ReactNode;
  discussion: ReactNode;
  /** RMP-FR-OZFI / RMP-FR-DTUN: the columns of a feature tab. Absent, the columns are fixed. */
  layout?: FeatureTabLayout;
  /** RMP-FR-NTCR: the change requests of a feature in the plan, and the open of one. */
  changeRequests?: { entries: readonly ChangeRequestEntry[]; onOpen: (key: string) => void };
  /** RMP-FR-JKKN: the coverage card of a feature in the plan. */
  coverage?: ReactNode;
  /** RMP-FR-KLYF: the change requests of a package. */
  packaged?: ReactNode;
}) {
  const root = useRef<HTMLDivElement>(null);
  const body = useRef<HTMLDivElement>(null);
  const prefix = useRef(`fv${Math.random().toString(36).slice(2, 8)}`).current;

  useEffect(() => {
    if (overlay) root.current?.focus();
  }, [overlay]);

  // RMP-FR-DXVQ: the overlay is modal, so Tab and Shift+Tab stay inside it.
  const trapTab = (e: React.KeyboardEvent<HTMLDivElement>) => {
    const dialog = root.current;
    if (!dialog) return;
    const nodes = Array.from(dialog.querySelectorAll<HTMLElement>(FOCUSABLE)).filter((n) => !n.closest("[hidden]"));
    if (nodes.length === 0) {
      e.preventDefault();
      return;
    }
    const first = nodes[0];
    const last = nodes[nodes.length - 1];
    const at = document.activeElement;
    if (at === dialog || !(at instanceof Node) || !dialog.contains(at)) {
      e.preventDefault();
      (e.shiftKey ? last : first).focus();
    } else if (e.shiftKey && at === first) {
      e.preventDefault();
      last.focus();
    } else if (!e.shiftKey && at === last) {
      e.preventDefault();
      first.focus();
    }
  };

  // RMP-FR-DXVQ / RMP-FR-IHMA: Escape closes the overlay; J and K move between the cards.
  const onKey = (e: React.KeyboardEvent<HTMLDivElement>) => {
    if (overlay && e.key === "Tab") {
      trapTab(e);
      return;
    }
    const field = (e.target as HTMLElement).closest("textarea, input, [contenteditable='true']");
    if (field) {
      // RMP-FR-DXVQ: Escape in a field that did not take it leaves the field; the next Escape closes the overlay.
      if (e.key === "Escape" && onClose && !e.defaultPrevented) {
        e.preventDefault();
        e.stopPropagation();
        root.current?.focus();
      }
      return;
    }
    if (e.key === "Escape" && onClose) {
      e.preventDefault();
      e.stopPropagation();
      onClose();
    } else if (!e.metaKey && !e.ctrlKey && !e.altKey && e.key.toLowerCase() === "j" && onNext) {
      e.preventDefault();
      onNext();
    } else if (!e.metaKey && !e.ctrlKey && !e.altKey && e.key.toLowerCase() === "k" && onPrevious) {
      e.preventDefault();
      onPrevious();
    }
  };

  const scrollTo = (id: string) => {
    const el = root.current?.querySelector(`#${id}`);
    if (el && typeof (el as HTMLElement).scrollIntoView === "function") {
      (el as HTMLElement).scrollIntoView({ behavior: "smooth", block: "start" });
    }
  };

  const doc = subject?.doc;
  const questions = doc?.more.find((m) => m.name === "Open questions");
  const update = subject?.update;
  const diffRow = update
    ? ({
        key: "update",
        kind: "modify_issue",
        state: "waiting",
        blockedBy: null,
        error: null,
        result: null,
        fields: { number: 0, title: subject.name, baseUpdatedAt: "", changes: [{ field: "body", before: update.before, after: update.after }] },
      } as MapPlanRow)
    : null;

  // The outline and the text, in both layouts. Only a view with a subject shows them.
  const outlineNav = doc && subject ? (
    <nav className="rmp-fv__outline" aria-label="Feature outline">
      <button type="button" className="rmp-fv__entry" onClick={() => scrollTo(anchor(prefix, "summary"))}>
        Summary and value
      </button>
      {/* RMP-FR-KILY: a body that does not follow the form shows no story count. */}
      {doc!.form && <p className="rmp-fv__group">Stories · {doc!.stories.length}</p>}
      {doc!.stories.map((s) => (
        <button key={s.id} type="button" className="rmp-fv__entry rmp-fv__entry--story" onClick={() => scrollTo(anchor(prefix, s.id))}>
          <span className="rmp-fv__story-id">{s.id}</span> {s.title}
          <span className="rmp-fv__count">{s.scenarios}</span>
        </button>
      ))}
      <p className="rmp-fv__group">More</p>
      {(["Qualities", "Out of scope", "Open questions"] as const).map((name) => (
        <button key={name} type="button" className="rmp-fv__entry" onClick={() => scrollTo(anchor(prefix, name))}>
          {name}
          {name === "Open questions" && questions && <span className="rmp-fv__count">{questions.items}</span>}
        </button>
      ))}
      {changeRequests && (
        <>
          <p className="rmp-fv__group">Change requests · {changeRequests.entries.length}</p>
          {changeRequests.entries.map((entry) => (
            <button
              key={entry.key}
              type="button"
              className="rmp-fv__entry rmp-fv__entry--story"
              onClick={() => changeRequests.onOpen(entry.key)}
              data-testid={`rmp-cr-${entry.key}`}
              title={entry.title}
            >
              <span className="rmp-fv__cr-title">{entry.title}</span>
              {entry.mark && <span className="badge badge--warn rmp-fv__cr-mark">{entry.mark}</span>}
            </button>
          ))}
        </>
      )}
      {coverage}
      <p className="rmp-fv__foot">
        {doc!.form && `${doc!.scenarios} ${doc!.scenarios === 1 ? "scenario" : "scenarios"} · `}
        {doc!.lines} lines
        <br />
        <span className="rmp-fv__place">{subject.place}</span>
      </p>
    </nav>
  ) : null;
  const textBlock = doc ? (
    <DocumentCodeContext.Provider value={renderCodeFence}>
      <div className="rmp-fv__text doc">
        {editing ?? (
          <>
            {diffRow && <BodyDiffView row={diffRow} />}
            <section id={anchor(prefix, "summary")}>
              <Parts parts={doc!.summary} story={null} selected={selectedScenario} onSelect={onSelectScenario} />
            </section>
            {doc!.stories.map((s) => (
              <section key={s.id} id={anchor(prefix, s.id)} className="rmp-fv__story">
                <h3>
                  <span className="rmp-fv__story-id">{s.id}</span> {s.title}{" "}
                  <span className="badge">{s.scenarios} {s.scenarios === 1 ? "scenario" : "scenarios"}</span>
                </h3>
                <Parts parts={s.parts} story={s.id} selected={selectedScenario} onSelect={onSelectScenario} />
              </section>
            ))}
            {doc!.more.map((m) => (
              <section key={m.name} id={anchor(prefix, m.name)}>
                <h3>{m.name}</h3>
                <Parts parts={m.parts} story={null} selected={selectedScenario} onSelect={onSelectScenario} />
              </section>
            ))}
            {packaged}
          </>
        )}
      </div>
    </DocumentCodeContext.Provider>
  ) : null;

  return (
    <div
      ref={root}
      className={overlay ? "modal rmp-fv rmp-fv--overlay" : "rmp-fv rmp-fv--tab"}
      role={overlay ? "dialog" : "region"}
      aria-modal={overlay ? true : undefined}
      aria-label={subject ? `${subject.label} ${subject.name}` : "Feature"}
      tabIndex={-1}
      onKeyDown={onKey}
      data-testid="rmp-feature-view"
    >
      <header className="modal__head rmp-fv__head">
        {subject && <span className={`badge badge--${subject.state === "in plan" ? "accent" : STATE_TONE[subject.state]}`}>{subject.state}</span>}
        {subject && <span className="rmp-fv__id">{subject.label}</span>}
        <span className="rmp-fv__name">{subject?.name ?? "Feature"}</span>
        {subject && <span className="rmp-fv__meta">{subject.meta}</span>}
        <span className="rmp-fv__spacer" />
        {position && (
          <span className="rmp-fv__nav">
            <button type="button" className="btn btn--ghost btn--icon" aria-label="Previous feature" disabled={!onPrevious} onClick={onPrevious}>
              ‹
            </button>
            <span className="rmp-fv__position">{position}</span>
            <button type="button" className="btn btn--ghost btn--icon" aria-label="Next feature" disabled={!onNext} onClick={onNext}>
              ›
            </button>
          </span>
        )}
        {onOpenAsTab && subject && (
          <button type="button" className="btn btn--ghost btn--sm" onClick={onOpenAsTab}>
            Open as tab
          </button>
        )}
        {onClose && (
          <button type="button" className="btn btn--ghost btn--icon" aria-label="Close" onClick={onClose}>
            ×
          </button>
        )}
      </header>
      {subject === null ? (
        <div className="rmp-fv__withdrawn">
          {/* RMP-FR-RBLK: the row of the view was withdrawn. */}
          <p role="status">This feature was withdrawn.</p>
          {onClose && (
            <button type="button" className="btn btn--sm" onClick={onClose}>
              Close
            </button>
          )}
        </div>
      ) : (
        <>
          {layout ? (
            <div
              ref={body}
              className="rmp-fv__body rmp-fv__body--tab"
              // RMP-FR-OZFI: the outline takes at most 40% of the tab, so the text and the
              // discussion keep their room in a narrow window.
              style={{ gridTemplateColumns: `min(${layout.outlineWidth}px, 40%) var(--dds-splitter-w) minmax(0, 1fr)` }}
            >
              {outlineNav}
              <OutlineSeparator width={layout.outlineWidth} onChange={layout.onOutlineWidth} boundsRef={body} />
              <div
                className="dds-split rmp-fv__split"
                ref={layout.split.splitRef}
                style={{ gridTemplateColumns: layout.split.view.hidden ? "1fr" : gridTemplate(layout.split.view.ratio) }}
                data-discussion={layout.split.view.hidden ? "hidden" : "shown"}
              >
                <div className="rmp-fv__textbox">
                  {textBlock}
                  {layout.layer}
                </div>
                <Splitter
                  ratio={layout.split.view.ratio}
                  onChange={layout.split.setRatio}
                  boundsRef={layout.split.splitRef}
                  hidden={layout.split.view.hidden}
                  label="Resize the feature text and discussion columns"
                  side="Feature text"
                />
                <div className="rmp-fv__discussion" hidden={layout.split.view.hidden}>
                  {discussion}
                </div>
              </div>
            </div>
          ) : (
            <div className="rmp-fv__body">
              {outlineNav}
              {textBlock}
              <div className="rmp-fv__discussion">{discussion}</div>
            </div>
          )}
          <footer className="modal__actions rmp-fv__bar">
            {barLine && <p className="rmp-fv__bar-line">{barLine}</p>}
            {(onNext || onPrevious) && (
              <span className="rmp-fv__keys" aria-hidden="true">
                <kbd>J</kbd> <kbd>K</kbd> next, previous
              </span>
            )}
            {actions}
          </footer>
        </>
      )}
    </div>
  );
}
