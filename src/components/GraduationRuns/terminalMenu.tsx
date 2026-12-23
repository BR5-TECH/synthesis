/**
 * The **Open terminal** menu of a run
 * (`../../../specifications/ui/GRU-graduation-runs.md` GRU-FR-DQCQ to
 * GRU-FR-MQKA): a host shell, or the agent CLI the run used, where it worked.
 */

import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent } from "react";
import { createPortal } from "react-dom";

import * as api from "../../api";
import { errorLogCode } from "../../errorLogCode";
import { logInfo, logWarn } from "../../logging";
import { agentCliBlock, runAgent } from "../../state/graduation";
import { upsertTerminal } from "../../state/terminals";
import { kindName } from "../../state/terminalGroups";
import type {
  CliVendor,
  GraduationRun,
  TargetRef,
  TerminalKind,
  TerminalSummary,
  TerminalTarget,
} from "../../types";
import { Icon } from "../icons";
import { placeUnder, useOutsideClose } from "../Terminals/menuFrame";
import { failureText } from "../Terminals/NewTerminalMenu";

export function RunTerminalMenu({
  run,
  target,
  anchor,
  onClose,
  onCreated,
}: {
  run: GraduationRun;
  target: TargetRef;
  /** The button that opened the menu. */
  anchor: HTMLElement;
  /** `restoreFocus` is true where the keyboard closed the menu. */
  onClose: (restoreFocus: boolean) => void;
  onCreated: (session: TerminalSummary) => void;
}) {
  const [targets, setTargets] = useState<TerminalTarget[] | "reading" | "failed">("reading");
  const [failure, setFailure] = useState<string | null>(null);
  const [pos, setPos] = useState<{ left: number; top: number } | null>(null);
  const frameRef = useRef<HTMLDivElement>(null);
  const busy = useRef(false);
  const mounted = useRef(true);
  const closeRef = useRef(onClose);
  closeRef.current = onClose;
  const placed = pos !== null;

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  // GRU-FR-VWPP: the targets are read each time the menu opens.
  useEffect(() => {
    let live = true;
    api
      .listTerminalTargets()
      .then((list) => {
        if (live) setTargets(list);
      })
      .catch((err) => {
        logWarn(["frontend"], "terminal targets read failed for a run", {
          runId: run.id,
          code: errorLogCode(err),
        });
        if (live) setTargets("failed");
      });
    return () => {
      live = false;
    };
  }, [run.id]);

  useLayoutEffect(() => {
    const frame = frameRef.current;
    if (frame) setPos(placeUnder(anchor, frame));
  }, [anchor, targets, failure]);

  // GRU-FR-MQKA: the focus goes to the first entry. A hidden element takes no
  // focus, so this waits until the menu is placed.
  useLayoutEffect(() => {
    if (placed) frameRef.current?.querySelector<HTMLElement>('[role="menuitem"]')?.focus();
  }, [placed]);

  useOutsideClose(frameRef, anchor, () => closeRef.current(false));

  useEffect(() => {
    const onKey = (e: globalThis.KeyboardEvent) => {
      // Tab leaves the menu from the button that opened it.
      if (e.key !== "Escape" && e.key !== "Tab") return;
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
      }
      closeRef.current(true);
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, []);

  const agent = runAgent(run);
  const agentLabel = agent.vendor ? kindName("agent_cli", agent.vendor) : "Agent CLI";
  const agentReason =
    agent.vendor === null
      ? agent.reason
      : targets === "reading"
        ? "Reading targets…"
        : targets === "failed"
          ? "The targets could not be read."
          : agentCliBlock(agent.vendor, target, targets);

  const open = async (kind: TerminalKind, vendor: CliVendor | null) => {
    if (busy.current) return;
    busy.current = true;
    setFailure(null);
    try {
      const session = await api.createTerminal(target, kind, vendor);
      upsertTerminal(session);
      logInfo(["frontend"], "terminal opened for a run", { runId: run.id, kind });
      // A menu that closed while the call ran opens no tab. The session still
      // shows as a row (TRM-FR-JZPT).
      if (mounted.current) onCreated(session);
    } catch (err) {
      logWarn(["frontend"], "terminal create failed for a run", {
        runId: run.id,
        kind,
        code: errorLogCode(err),
      });
      if (mounted.current) setFailure(failureText(err));
    } finally {
      busy.current = false;
    }
  };

  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    const items = Array.from(
      frameRef.current?.querySelectorAll<HTMLElement>('[role="menuitem"]') ?? [],
    );
    const at = items.indexOf(document.activeElement as HTMLElement);
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const step = e.key === "ArrowDown" ? 1 : -1;
      items[(at + step + items.length) % items.length]?.focus();
    } else if ((e.key === "Enter" || e.key === " ") && at >= 0) {
      e.preventDefault();
      items[at].click();
    }
  };

  return createPortal(
    <div
      ref={frameRef}
      className="menu new-terminal-menu"
      role="menu"
      aria-label="Open terminal"
      style={{
        position: "fixed",
        left: pos?.left ?? 0,
        top: pos?.top ?? 0,
        visibility: pos ? undefined : "hidden",
        zIndex: "var(--z-overlay)",
      }}
      onKeyDown={onKeyDown}
      // One highlight: the entry under the pointer takes the focus.
      onMouseOver={(e) => {
        (e.target as HTMLElement).closest<HTMLElement>('[role="menuitem"]')?.focus();
      }}
    >
      <div
        role="menuitem"
        tabIndex={-1}
        className="menu-item"
        onClick={() => void open("host_shell", null)}
      >
        <Icon.Terminal size={13} aria-hidden="true" />
        <span className="new-terminal-menu__text">
          <span className="new-terminal-menu__name">Host shell</span>
        </span>
      </div>
      <div
        role="menuitem"
        tabIndex={-1}
        className={agentReason ? "menu-item menu-item--disabled" : "menu-item"}
        aria-label={agentLabel}
        aria-description={agentReason ?? undefined}
        aria-disabled={agentReason ? true : undefined}
        onClick={() => {
          if (!agentReason && agent.vendor) void open("agent_cli", agent.vendor);
        }}
      >
        <Icon.Agents size={13} aria-hidden="true" />
        <span className="new-terminal-menu__text">
          <span className="new-terminal-menu__name">{agentLabel}</span>
          {agentReason && (
            <span className="new-terminal-menu__reason graduation__place-menu-reason">
              {agentReason}
            </span>
          )}
        </span>
      </div>
      {failure && (
        <p className="new-terminal-menu__error" role="alert">
          {failure}
        </p>
      )}
    </div>,
    document.body,
  );
}
