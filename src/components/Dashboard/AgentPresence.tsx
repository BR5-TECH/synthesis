/**
 * The control of the default agent in the top chrome, and its small window
 * (`GPR-gerald-presence.md`). The control reads the inbox and the turns of the
 * Dashboard conversation. It starts no turn and no poll.
 */
import { useCallback, useEffect, useMemo, useRef } from "react";

import * as api from "../../api";
import { onWorktreeContextChanged } from "../../events";
import { onFactoryInboxChanged } from "../../factoryEvents";
import { logDebug } from "../../logging";
import { requestDashboardAttention } from "../../state/dashboardRequests";
import type { SideThing } from "../../state/dashboardView";
import { useDefaultAgentName } from "../../state/defaultAgentName";
import type { EditSessionStore } from "../../state/editSessions";
import { fileColumn, setColumnHidden } from "../../state/discussionColumn";
import { requestProjectView } from "../../state/editorViews";
import { useHasNewMessage } from "../../state/newMessages";
import type { AgentTurn, InboxItem, Tab } from "../../types";
import { useAgentTurns } from "../Agents";
import { useWidget } from "../dashboardWidget";
import { ReopenHostContext } from "../discussion/MessageDiagram";
import { Icon } from "../icons";
import { AgentMark } from "./AgentMark";
import { openThing } from "./openThing";
import { subjectOfTab } from "./tabSubject";
import { focusConversationComposer } from "./talk/focusComposer";
import { CompactConversation } from "./talk/CompactConversation";
import { FACTORY_ERROR_TEXT } from "./useDashboardData";

export const isConversationTurn = ({ origin: { target } }: AgentTurn): boolean =>
  target.kind === "factory" && target.surface === "floor";

/** GPR-FR-KTBU: the state of the control in words. */
export function presenceWords(name: string, works: boolean, waits: number, fresh = false): string {
  const parts = [
    works ? "works" : null,
    // GPR-FR-NVWM
    fresh ? "new message" : null,
    waits > 0 ? `${waits} ${waits === 1 ? "waits" : "wait"} for you` : null,
  ];
  return [name, ...parts.filter((part) => part !== null)].join(", ");
}

/** GPR-FR-NOBA: the items of the inbox, read again on each change of it. */
function useWaitCount(): number {
  const { state, refresh, reset } = useWidget<InboxItem[]>("factory_inbox", api.listFactoryInbox, FACTORY_ERROR_TEXT);
  useEffect(() => {
    refresh();
    const pending = [
      onFactoryInboxChanged(() => refresh()),
      onWorktreeContextChanged(() => {
        reset();
        refresh();
      }),
    ];
    return () => pending.forEach((p) => void p.then((un) => un()).catch(() => {}));
  }, [refresh, reset]);
  return state.data?.length ?? 0;
}

export function AgentPresence({
  projectKey,
  tab,
  sessions,
  open,
  onOpenChange,
  onOverlayOpening,
  onGoHome,
}: {
  projectKey?: string;
  /** The active tab. */
  tab: Tab | undefined;
  sessions: EditSessionStore;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** SNV-FR-56: the window closes every other floating overlay. */
  onOverlayOpening: () => void;
  onGoHome: () => void;
}) {
  const name = useDefaultAgentName();
  const waits = useWaitCount();
  const works = useAgentTurns(true).some(isConversationTurn);
  const fresh = useHasNewMessage(projectKey);
  const root = useRef<HTMLDivElement>(null);
  const control = useRef<HTMLButtonElement>(null);
  const subject = useMemo(() => subjectOfTab(tab), [tab]);

  const home = !tab || tab.id === "dashboard";
  // GPR-FR-WEHX: the tab of a file on disk has a column that shows the conversation.
  const path = tab?.kind === "editor" || tab?.kind === undefined ? (tab?.artifactId ?? null) : null;
  const hasColumn = !home && path !== null && !tab?.streamId;

  const activate = () => {
    logDebug(["frontend"], "agent control activated", { on: home ? "dashboard" : hasColumn ? "document" : "tab", waits });
    if (home) requestDashboardAttention(waits > 0);
    else if (hasColumn) {
      setColumnHidden(fileColumn(path), false);
      requestProjectView(path);
      focusConversationComposer();
    } else if (open) onOpenChange(false);
    else {
      onOverlayOpening();
      onOpenChange(true);
      focusConversationComposer();
    }
  };

  // A window that no longer has its tab closes: the control means another thing there.
  const tabId = tab?.id;
  const change = useRef(onOpenChange);
  change.current = onOpenChange;
  useEffect(() => () => change.current(false), [tabId]);

  useEffect(() => {
    if (!open) return;
    const onDown = (e: MouseEvent) => {
      if (!root.current?.contains(e.target as Node)) change.current(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.defaultPrevented) return;
      change.current(false);
      control.current?.focus();
    };
    document.addEventListener("mousedown", onDown);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onDown);
      document.removeEventListener("keydown", onKey);
    };
  }, [open]);

  // GPR-FR-ILUL: the window comes back when the viewer of one of its diagrams closes.
  const reopen = useCallback(() => {
    change.current(true);
    focusConversationComposer();
  }, []);

  const show = useCallback((thing: SideThing) => {
    change.current(false);
    openThing(thing);
  }, []);

  return (
    <div className="gerald" ref={root}>
      <button
        ref={control}
        type="button"
        className="gerald__control"
        data-testid="agent-presence"
        data-state={waits > 0 ? "needs" : works ? "works" : "quiet"}
        aria-label={presenceWords(name, works, waits, fresh)}
        aria-haspopup={home || hasColumn ? undefined : "dialog"}
        aria-expanded={home || hasColumn ? undefined : open}
        onClick={activate}
      >
        <AgentMark size={14} quiet={!works && waits === 0} works={works} />
        {name}
        {fresh && <span className="gerald__dot" aria-hidden="true" data-testid="agent-presence-new" />}
        {waits > 0 && <span className="gerald__count">{waits > 99 ? "99+" : waits}</span>}
      </button>
      {open && !home && !hasColumn && (
        <div className="gerald__window" role="dialog" aria-label={name}>
          <div className="gerald__head">
            <AgentMark size={14} works={works} />
            <span>{name}</span>
            <button
              type="button"
              className="icon-btn"
              aria-label="Open the Dashboard"
              title="Open the Dashboard"
              onClick={() => {
                onOpenChange(false);
                onGoHome();
                focusConversationComposer();
              }}
            >
              <Icon.ExternalLink size={14} />
            </button>
            <button
              type="button"
              className="icon-btn"
              aria-label="Close"
              title="Close"
              onClick={() => {
                onOpenChange(false);
                control.current?.focus();
              }}
            >
              <Icon.X size={14} />
            </button>
          </div>
          <ReopenHostContext.Provider value={reopen}>
            <CompactConversation owner="agent-presence" sessions={sessions} subject={subject} onShow={show} />
          </ReopenHostContext.Provider>
        </div>
      )}
    </div>
  );
}
