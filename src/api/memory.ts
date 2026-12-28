/**
 * The memory of the default agent (`../../specifications/core/MEM-agent-memory.md`):
 * its commands and its change event.
 */
import type { UnlistenFn } from "@tauri-apps/api/event";

import { listenProject } from "../projectEvents";
import type {
  AgentDream,
  MemoryChanged,
  MemoryDraft,
  MemoryEntry,
  MemoryEvent,
  MemoryScope,
  MemorySettings,
  MemoryStatus,
  RecalledEntry,
} from "../types";
import { loadDefaultAgent } from "./integrations";
import { invoke } from "./invoke";

/** MEM-FR-HKGQ. */
export const AGENT_MEMORY_CHANGED = "agent-memory-changed";
/** DRM contract surface: a dream that changed something ended. */
export const AGENT_DREAM_ENDED = "agent-dream-ended";

/** The owner of the last read, so a change of another memory is left out. */
let shown: string | null = null;
let asking: Promise<string> | null = null;

/**
 * MMU-FR-HUZG: the identity of the default agent, whose memory the interface
 * shows. It is read each time, because a window can go to another computer, and
 * calls that start together share one read.
 */
function memoryOwner(): Promise<string> {
  asking ??= loadDefaultAgent()
    .then(({ agent }) => {
      // AGR-FR-EIQA: no identity can be read now, and so no memory.
      if (!agent.identity) throw "memory_unavailable";
      shown = agent.identity;
      return shown;
    })
    .finally(() => {
      asking = null;
    });
  return asking;
}

export const onAgentMemoryChanged = (
  handler: (change: MemoryChanged) => void,
): Promise<UnlistenFn> =>
  listenProject<MemoryChanged>(AGENT_MEMORY_CHANGED, (ev) => {
    if (shown === null || ev.payload.owner === shown) handler(ev.payload);
  });

/** The entries of a scope, the newest change first. No status gives each one. */
export const listAgentMemory = async (
  scope: MemoryScope,
  status: MemoryStatus | null,
  query: string,
) =>
  invoke<RecalledEntry[]>("list_agent_memory", { owner: await memoryOwner(), scope, status, query });

/** With an id, it changes that entry. */
export const saveAgentMemoryEntry = async (
  scope: MemoryScope,
  draft: MemoryDraft,
  id: string | null,
) => invoke<MemoryEntry>("save_agent_memory_entry", { owner: await memoryOwner(), scope, draft, id });

export const pinAgentMemoryEntry = async (scope: MemoryScope, id: string, pinned: boolean) =>
  invoke<MemoryEntry>("pin_agent_memory_entry", { owner: await memoryOwner(), scope, id, pinned });

/** MMU-FR-TMNT: the agent uses the entry no more. It stays with the forgotten ones. */
export const retireAgentMemoryEntry = async (scope: MemoryScope, id: string) =>
  invoke<MemoryEntry>("retire_agent_memory_entry", { owner: await memoryOwner(), scope, id });

/** MEM-FR-RDYM: for good. With no id, the whole scope of the owner goes. */
export const eraseAgentMemory = async (scope: MemoryScope, id: string | null) =>
  invoke<null>("erase_agent_memory", { owner: await memoryOwner(), scope, id });

/** DRM-FR-SMYA: the dreams that changed something, newest first. */
export const listAgentDreams = async (limit: number) =>
  invoke<AgentDream[]>("list_agent_dreams", { owner: await memoryOwner(), limit });

export const onAgentDreamEnded = (handler: () => void): Promise<UnlistenFn> =>
  listenProject<{ owner: string; dreamId: string }>(AGENT_DREAM_ENDED, () => handler());

/** What the turns of one discussion changed, oldest first. */
export const listAgentMemoryEvents = async (discussionId: string) =>
  invoke<MemoryEvent[]>("list_agent_memory_events", { owner: await memoryOwner(), discussionId });

/** MEM-FR-LLCU. The event names the memory that it changed. */
export const undoAgentMemoryChange = (event: Pick<MemoryEvent, "id" | "owner">) =>
  invoke<null>("undo_agent_memory_change", { owner: event.owner, eventId: event.id });

export const loadAgentMemorySettings = () =>
  invoke<MemorySettings>("load_agent_memory_settings");

export const saveAgentMemorySettings = (settings: MemorySettings) =>
  invoke<MemorySettings>("save_agent_memory_settings", { settings });

const REASONS: Record<string, string> = {
  memory_invalid: "The text is empty, or it is too long. A title has at most 120 characters, and a text at most 1000.",
  memory_secret: "This looks like a password, a key, or a token. Memory never keeps one.",
  memory_not_found: "This entry is not in the memory any more.",
  memory_full: "The memory is full. Erase an entry first.",
  memory_kept: "The author keeps this entry as it is.",
  memory_off: "The memory is off.",
  memory_unknown_owner: "This memory belongs to no agent of this computer.",
  memory_unavailable: "The memory file can not be read. The Logs panel says why.",
  undo_not_possible: "This can not be undone any more, because the entry changed later.",
  no_project_open: "No project is open.",
};

/** The refusals of MEM, as the author reads them. */
export function memoryErrorMessage(e: unknown): string {
  const raw = e instanceof Error ? e.message : String(e);
  return REASONS[raw] ?? raw;
}
