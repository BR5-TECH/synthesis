/**
 * The memory of the default agent (`../../specifications/core/MEM-agent-memory.md`):
 * its commands and its change event.
 */
import type { UnlistenFn } from "@tauri-apps/api/event";

import { listenProject } from "../projectEvents";
import type {
  MemoryChanged,
  MemoryDraft,
  MemoryEntry,
  MemoryEvent,
  MemoryScope,
  MemorySettings,
  MemoryStatus,
  RecalledEntry,
} from "../types";
import { invoke } from "./invoke";

/** MEM-FR-HKGQ. */
export const AGENT_MEMORY_CHANGED = "agent-memory-changed";

export const onAgentMemoryChanged = (
  handler: (change: MemoryChanged) => void,
): Promise<UnlistenFn> =>
  listenProject<MemoryChanged>(AGENT_MEMORY_CHANGED, (ev) => handler(ev.payload));

/** The entries of a scope, the newest change first. No status gives each one. */
export const listAgentMemory = (scope: MemoryScope, status: MemoryStatus | null, query: string) =>
  invoke<RecalledEntry[]>("list_agent_memory", { scope, status, query });

/** With an id, it changes that entry. */
export const saveAgentMemoryEntry = (scope: MemoryScope, draft: MemoryDraft, id: string | null) =>
  invoke<MemoryEntry>("save_agent_memory_entry", { scope, draft, id });

export const pinAgentMemoryEntry = (scope: MemoryScope, id: string, pinned: boolean) =>
  invoke<MemoryEntry>("pin_agent_memory_entry", { scope, id, pinned });

/** MEM-FR-RDYM: for good. With no id, the whole scope goes. */
export const eraseAgentMemory = (scope: MemoryScope, id: string | null) =>
  invoke<null>("erase_agent_memory", { scope, id });

/** What the turns and the reviews of one discussion changed, oldest first. */
export const listAgentMemoryEvents = (discussionId: string) =>
  invoke<MemoryEvent[]>("list_agent_memory_events", { discussionId });

/** MEM-FR-LLCU. */
export const undoAgentMemoryChange = (eventId: string) =>
  invoke<null>("undo_agent_memory_change", { eventId });

export const loadAgentMemorySettings = () =>
  invoke<MemorySettings>("load_agent_memory_settings");

export const saveAgentMemorySettings = (settings: MemorySettings) =>
  invoke<MemorySettings>("save_agent_memory_settings", { settings });

const REASONS: Record<string, string> = {
  memory_invalid: "The text is empty, or it is too long. A title has at most 120 characters, and a text at most 1000.",
  memory_secret: "This looks like a password, a key, or a token. Memory never keeps one.",
  memory_not_found: "This entry is not in the memory any more.",
  memory_full: "The memory is full. Erase an entry first.",
  memory_off: "The memory is off.",
  memory_unavailable: "The memory file can not be read. The Logs panel says why.",
  undo_not_possible: "This can not be undone any more, because the entry changed later.",
  no_project_open: "No project is open.",
};

/** The refusals of MEM, as the author reads them. */
export function memoryErrorMessage(e: unknown): string {
  const raw = e instanceof Error ? e.message : String(e);
  return REASONS[raw] ?? raw;
}
