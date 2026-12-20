import { Icon } from "../icons";
import { SplitControls, type SplitRatio } from "../DraftDiscussion";
import type { EditMode } from "../../state/editHistory";
import { TocControl } from "./TocControl";
import { SHOW_API_VIEW, SHOW_OPENAPI_SOURCE } from "./OpenApiView";
import type { DocumentOutline } from "./useDocumentOutline";

/**
 * EDT-FR-16: the Editor's primary actions rendered as graphical icon controls in
 * a single right-aligned cluster — the pending proposal indication, the table
 * of contents control (EDT-FR-LGQA), the WYSIWYG⇄source mode toggle
 * (EDT-FR-17), and the discussion column's split controls at the trailing end
 * (DDS-FR-PNXR, DDS-FR-XQMF). The table of contents control and the toggle are
 * a pair, with no control between them. `mode`/`onToggleMode` are omitted on
 * surfaces without dual-mode editing (the mock).
 *
 * The cluster carries no Save control: an artifact writes itself (EDT-FR-70), so
 * a control to write it would either do nothing or duplicate what has already
 * happened. The unsaved badge stays, because whether the buffer has reached disk
 * is still worth reading (EDT-FR-04) even once nobody has to act on it.
 */
interface ActionClusterProps {
  dirty: boolean;
  mode?: EditMode;
  onToggleMode?: () => void;
  /**
   * PCR-FR-WLTE / EDT-FR-RWTG: the toggle is disabled while a proposal is
   * pending, and this is the reason it states.
   */
  modeLocked?: string;
  /** DTV-FR-VZNE: the toggle of a reader shows a view and edits nothing. */
  readerMode?: boolean;
  /**
   * CMT-FR-29 / DDS-FR-XQMF: the discussion column's presets, accelerator hint,
   * and hide control. Omitted on surfaces with no column (a draft's embedded
   * Editor, the mock). Present in **both** editing modes, so switching to raw
   * text never hides the way to the discussions.
   */
  split?: {
    ratio: SplitRatio;
    hidden: boolean;
    onRatioChange: (ratio: SplitRatio) => void;
    onToggle: () => void;
  };
  /**
   * PCR-FR-16 / EDT-FR-84: the pending indication an artifact carrying an
   * undecided proposed change renders, which opens the review on it.
   *
   * In this cluster rather than in a chrome of its own (EDT-FR-84), present
   * whichever editing mode the tab is in, and absent altogether for an artifact
   * carrying no pending proposal — there being no third kind of indication.
   */
  proposal?: { onOpen: () => void };
  /**
   * NAW-FR-13: a surface whose writes are its own to report — a draft, whose
   * prompt writes itself and which therefore reports whether the pending edit
   * has landed rather than offering a Save (`NAW-new-artifact.md`).
   *
   * It takes the place of the unsaved badge rather than standing beside it: the
   * two say the same thing about the same buffer, and it belongs **in** this row
   * rather than floating over it — placed over the row it would sit exactly
   * where the trailing control does.
   */
  report?: string;
  /**
   * EDT-FR-LGQA: the table of contents control, directly before the mode
   * toggle. Present over a Markdown file alone.
   */
  outline?: DocumentOutline;
  /**
   * CAD-FR-OJTD: the Diagram / Source toggle of an Architecture tab, in the
   * place of the editing-mode toggle.
   */
  architecture?: { view: "diagram" | "source"; onToggle: () => void };
  /**
   * OAV-FR-VGZC: the API / Source toggle of an OpenAPI tab, in the place of
   * the editing-mode toggle. OAV-FR-YRSL: disabled while a proposal is pending.
   */
  openApi?: { view: "api" | "source"; onToggle: () => void; disabled?: boolean };
  /** HLE-FR-WLMF: the control that hides and shows the HLD outline. */
  hldOutline?: { hidden: boolean; onToggle: () => void };
}

export function ActionCluster({
  dirty,
  mode,
  onToggleMode,
  modeLocked,
  readerMode = false,
  split,
  proposal,
  report,
  outline,
  architecture,
  openApi,
  hldOutline,
}: ActionClusterProps) {
  return (
    <div className="editor__actions">
      {report ? (
        <span className="editor__report t-ui-xs" data-dirty={dirty === true}>
          {report}
        </span>
      ) : (
        dirty && (
          <span className="badge badge--warn" style={{ marginRight: 4 }}>
            ● unsaved
          </span>
        )
      )}
      {/* PCR-FR-16: the way back to a review that was dismissed, and the way in
          to one that arrived while the tab was closed. It clears the moment the
          proposal is decided, because it renders from the held reading of
          PCR-FR-27 rather than from anything this component keeps. */}
      {proposal && (
        <button
          className="btn btn--ghost btn--icon editor__proposal-indication"
          aria-label="Review the proposed edits to this prompt"
          title="An edit has been proposed to this file. Go to the first edit to decide."
          data-testid="editor-prompt-proposal-indication"
          data-active
          onClick={proposal.onOpen}
        >
          <Icon.Diff size={15} />
        </button>
      )}
      {/* EDT-FR-LGQA: directly before the mode toggle, with no control
          between them. */}
      {/* HLE-FR-WLMF: the HLD outline of an HLD file. */}
      {hldOutline && (
        <button
          className="btn btn--ghost btn--icon"
          aria-label={hldOutline.hidden ? "Show the HLD outline" : "Hide the HLD outline"}
          title={hldOutline.hidden ? "Show the HLD outline" : "Hide the HLD outline"}
          aria-pressed={!hldOutline.hidden}
          data-testid="hld-outline-toggle"
          onClick={hldOutline.onToggle}
        >
          <Icon.PanelRight size={15} />
        </button>
      )}
      {outline && <TocControl outline={outline} />}
      {mode && onToggleMode && (
        <button
          className="btn btn--ghost btn--icon"
          aria-label={modeToggleLabel(mode, readerMode)}
          title={modeLocked ?? modeToggleLabel(mode, readerMode)}
          aria-description={modeLocked}
          disabled={modeLocked !== undefined}
          data-active={mode === "text"}
          data-testid="editor-mode-toggle"
          onClick={onToggleMode}
        >
          {mode === "wysiwyg" ? <Icon.Code size={15} /> : <Icon.Doc size={15} />}
        </button>
      )}
      {/* CAD-FR-OJTD, CAD-FR-QADV: enabled in every state of the tab, because
          a switch of the view changes no byte. */}
      {architecture && (
        <button
          className="btn btn--ghost btn--icon"
          aria-label={
            architecture.view === "diagram"
              ? "Show architecture source"
              : "Show architecture diagram"
          }
          title={
            architecture.view === "diagram"
              ? "Show architecture source"
              : "Show architecture diagram"
          }
          data-active={architecture.view === "source"}
          data-testid="architecture-view-toggle"
          onClick={architecture.onToggle}
        >
          {architecture.view === "diagram" ? (
            <Icon.Code size={15} />
          ) : (
            <Icon.Architecture size={15} />
          )}
        </button>
      )}
      {/* OAV-FR-VGZC, OAV-FR-EGNA: enabled in a tab that takes no input,
          because a switch of the view changes no byte. */}
      {openApi && (
        <button
          className="btn btn--ghost btn--icon"
          aria-label={openApi.view === "api" ? SHOW_OPENAPI_SOURCE : SHOW_API_VIEW}
          title={openApi.view === "api" ? SHOW_OPENAPI_SOURCE : SHOW_API_VIEW}
          data-active={openApi.view === "source"}
          data-testid="openapi-view-toggle"
          disabled={openApi.disabled === true}
          onClick={openApi.onToggle}
        >
          {openApi.view === "api" ? <Icon.Code size={15} /> : <Icon.Api size={15} />}
        </button>
      )}
      {/* EDT-FR-16 / DDS-FR-XQMF: the column's controls at the trailing end,
          with the hide control last in both states. */}
      {split && (
        <span className="editor__split-controls">
          <SplitControls
            ratio={split.ratio}
            hidden={split.hidden}
            onRatioChange={split.onRatioChange}
            onToggle={split.onToggle}
            toggleTestId="editor-discussion-toggle"
          />
        </span>
      )}
    </div>
  );
}

/** Mock toolbar: the static formatting affordances plus the shared cluster. */
export function EditorToolbar({ dirty }: { dirty: boolean }) {
  return (
    <div className="editor__toolbar">
      <button className="btn btn--ghost btn--sm" title="Bold">
        <b style={{ fontFamily: "serif" }}>B</b>
      </button>
      <button className="btn btn--ghost btn--sm" title="Italic">
        <i style={{ fontFamily: "serif" }}>I</i>
      </button>
      <button className="btn btn--ghost btn--sm" title="Code">
        <span style={{ fontFamily: "var(--font-mono)" }}>{"<>"}</span>
      </button>
      <span className="sep--v" style={{ height: 18, margin: "0 6px" }} />
      {/* EDT-FR-UPNB: the block group, closed. */}
      <button className="btn btn--ghost btn--sm" title="Heading">Hx ▾</button>
      <button className="btn btn--ghost btn--sm" title="Vertical break">Vx ▾</button>
      <button className="btn btn--ghost btn--sm" title="Alignment">Ax ▾</button>
      <span className="sep--v" style={{ height: 18, margin: "0 6px" }} />
      <button className="btn btn--ghost btn--sm" title="Bulleted list">
        •
      </button>
      <button className="btn btn--ghost btn--sm" title="Numbered">
        1.
      </button>
      <button className="btn btn--ghost btn--sm" title="Quote">
        ”
      </button>
      <div className="spacer" />
      <ActionCluster dirty={dirty} />
    </div>
  );
}

function modeToggleLabel(mode: string, reader: boolean): string {
  const verb = reader ? "Show" : "Edit";
  return mode === "wysiwyg" ? `${verb} as Markdown source` : `${verb} as rich text`;
}
