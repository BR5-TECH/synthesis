/**
 * OAV-FR-BMQE – OAV-FR-UQCP: the two views of an Editor tab on an OpenAPI file.
 * The Source view is the source surface of the file
 * (`ESH-editor-source-files.md` ESH-FR-SSDV). The API view is the Swagger UI
 * rendering of the buffer, read-only in every state of the tab.
 */
import {
  Component,
  Suspense,
  lazy,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";

import { logDebug, logWarn } from "../../logging";
import { mayBeOpenApiFile, readOpenApi, type OpenApiRead } from "../../state/openApi";

export type OpenApiMode = "api" | "source";

/** OAV-FR-VGZC: the name and the tooltip of the toggle, by the view it shows. */
export const SHOW_OPENAPI_SOURCE = "Show OpenAPI source";
export const SHOW_API_VIEW = "Show API view";
/** OAV-FR-HFQO: the statement and the control of a buffer that does not read. */
export const OPENAPI_ERROR = "The OpenAPI document has an error";
export const SHOW_SOURCE = "Show source";

/** OAV-FR-NWUA: the API view reads the buffer this long after the last change. */
export const OPENAPI_SETTLE_MS = 250;

/** OAV-FR-UQCP: the Swagger UI code loads the first time an API view shows. */
const OpenApiSwagger = lazy(() => import("./OpenApiSwagger"));

export interface OpenApiViewState {
  /** The tab is an OpenAPI tab and has the toggle. */
  active: boolean;
  view: OpenApiMode;
  toggle: () => void;
  /** OAV-FR-HFQO: shows the Source view, with the caret at `line` when given. */
  showSource: (line?: number) => void;
  /** The read of the settled buffer that the API view shows. */
  read: OpenApiRead;
}

/**
 * OAV-FR-PLTS, OAV-FR-JCYE, OAV-FR-ZTMB: the view of an OpenAPI tab.
 *
 * The view is decided once, when the buffer has loaded: the API view for an
 * OpenAPI document, else the Source view. After that, a buffer that becomes an
 * OpenAPI document gives the toggle and keeps the Source view, and a buffer
 * that reads as another document takes the toggle away.
 */
export function useOpenApiView({
  name,
  eligible,
  loaded,
  buffer,
  findActive,
  focusedThread,
  sourceRef,
}: {
  /** The name of the file, which decides whether it can be an OpenAPI file. */
  name: string;
  /** The tab is a source file that is not an Architecture artifact. */
  eligible: boolean;
  loaded: boolean;
  buffer: string;
  findActive: boolean;
  focusedThread: string | null;
  sourceRef: React.RefObject<HTMLTextAreaElement | null>;
}): OpenApiViewState {
  const possible = eligible && mayBeOpenApiFile(name);
  const [has, setHas] = useState(false);
  const [view, setView] = useState<OpenApiMode>("source");
  const viewRef = useRef(view);
  viewRef.current = view;
  // A state and not a ref: the effects below must read the buffer of the
  // render after the decision, not the one before it.
  const [decided, setDecided] = useState(false);
  const [settled, setSettled] = useState(buffer);

  // OAV-FR-PLTS: decide the opening view from the loaded buffer at once.
  // OAV-FR-ZTMB: a tab that opens with Find open or on a comment thread opens
  // on the source, which they work on.
  useEffect(() => {
    if (!possible || !loaded || decided) return;
    setDecided(true);
    setSettled(buffer);
    if (readOpenApi(name, buffer).state === "openapi") {
      setHas(true);
      if (!findActive && focusedThread === null) {
        setView("api");
        logDebug(["frontend"], "the OpenAPI view changed", { view: "api" });
      }
    }
  }, [possible, loaded, buffer, name, decided, findActive, focusedThread]);

  // OAV-FR-NWUA: read the buffer again a short time after the last change.
  useEffect(() => {
    if (!possible || !decided || buffer === settled) return;
    const timer = setTimeout(() => setSettled(buffer), OPENAPI_SETTLE_MS);
    return () => clearTimeout(timer);
  }, [possible, decided, buffer, settled]);

  const read = useMemo<OpenApiRead>(
    () => (possible ? readOpenApi(name, settled) : { state: "other" }),
    [possible, name, settled],
  );

  const switchTo = useCallback((next: OpenApiMode) => {
    if (viewRef.current === next) return;
    viewRef.current = next;
    // OAV-FR-IMRY: the name of the new view, and no text of the document.
    logDebug(["frontend"], "the OpenAPI view changed", { view: next });
    setView(next);
  }, []);

  // OAV-FR-PLTS, OAV-FR-JCYE: the toggle follows the settled read. An error
  // keeps the toggle that the tab has.
  useEffect(() => {
    if (!decided) return;
    if (read.state === "openapi") setHas(true);
    else if (read.state === "other") {
      setHas(false);
      switchTo("source");
    }
  }, [decided, read, switchTo]);

  // OAV-FR-ZTMB: opening Find and activating a comment thread switch to the
  // source text, which they work on.
  const opened = useRef({ findActive, focusedThread });
  useEffect(() => {
    const last = opened.current;
    opened.current = { findActive, focusedThread };
    const started =
      (findActive && !last.findActive) ||
      (focusedThread !== null && focusedThread !== last.focusedThread);
    if (started && viewRef.current === "api") switchTo("source");
  }, [findActive, focusedThread, switchTo]);

  const showSource = useCallback(
    (line?: number) => {
      switchTo("source");
      if (line === undefined) return;
      requestAnimationFrame(() => {
        const el = sourceRef.current;
        if (!el) return;
        let offset = 0;
        for (let at = 1; at < line; at++) {
          const next = el.value.indexOf("\n", offset);
          if (next < 0) break;
          offset = next + 1;
        }
        el.focus();
        el.setSelectionRange(offset, offset);
      });
    },
    [switchTo, sourceRef],
  );

  const active = possible && has;
  return {
    active,
    view: active ? view : "source",
    toggle: () => switchTo(viewRef.current === "api" ? "source" : "api"),
    showSource,
    read,
  };
}

function Message({
  summary,
  detail,
  line,
  onShowSource,
}: {
  summary: string;
  detail?: string;
  line?: number;
  onShowSource: (line?: number) => void;
}) {
  return (
    <div className="openapi-view" data-testid="openapi-view">
      <div className="openapi-view__message" role="status">
        <p className="openapi-view__summary">{summary}</p>
        {detail !== undefined && <pre className="openapi-view__detail">{detail}</pre>}
        <button type="button" className="btn btn--sm" onClick={() => onShowSource(line)}>
          {SHOW_SOURCE}
        </button>
      </div>
    </div>
  );
}

/** OAV-FR-IMRY: a failure of Swagger UI shows a statement and logs a WARN. */
class RenderBoundary extends Component<
  { children: ReactNode; onShowSource: (line?: number) => void; resetKey: unknown },
  { failed: string | null; key: unknown }
> {
  state = { failed: null as string | null, key: this.props.resetKey };

  static getDerivedStateFromProps(
    props: { resetKey: unknown },
    state: { failed: string | null; key: unknown },
  ) {
    // A new document gives the renderer a new chance.
    return props.resetKey !== state.key ? { failed: null, key: props.resetKey } : null;
  }

  static getDerivedStateFromError(error: unknown) {
    return { failed: error instanceof Error ? error.message : String(error) };
  }

  componentDidCatch(error: unknown) {
    logWarn(["frontend"], "the API view could not render", {
      reason: error instanceof Error ? error.name : typeof error,
    });
  }

  render() {
    if (this.state.failed !== null) {
      return (
        <Message
          summary="The API view could not render the document"
          detail={this.state.failed}
          onShowSource={this.props.onShowSource}
        />
      );
    }
    return this.props.children;
  }
}

/** OAV-FR-BMQE, OAV-FR-HFQO: the API view of the settled buffer. */
export function OpenApiApiView({
  read,
  onShowSource,
}: {
  read: OpenApiRead;
  onShowSource: (line?: number) => void;
}) {
  if (read.state === "error") {
    return (
      <Message
        summary={OPENAPI_ERROR}
        detail={read.line !== undefined ? `Line ${read.line}: ${read.message}` : read.message}
        line={read.line}
        onShowSource={onShowSource}
      />
    );
  }
  if (read.state !== "openapi") return null;
  return (
    <div className="openapi-view" data-testid="openapi-view">
      <RenderBoundary onShowSource={onShowSource} resetKey={read.spec}>
        <Suspense
          fallback={
            <p className="openapi-view__message" role="status">
              Loading the API view…
            </p>
          }
        >
          <OpenApiSwagger spec={read.spec} />
        </Suspense>
      </RenderBoundary>
    </div>
  );
}
