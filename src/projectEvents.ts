import { listen, type EventCallback, type UnlistenFn } from "@tauri-apps/api/event";
import { getWindowProjectId } from "./api/invoke";

/** The label of this window, or `null` where no backend made it. */
function ownLabel(): string | null {
  const internals = (
    globalThis as {
      __TAURI_INTERNALS__?: { metadata?: { currentWebview?: { label?: string } } };
    }
  ).__TAURI_INTERNALS__;
  return internals?.metadata?.currentWebview?.label ?? null;
}

/**
 * RNC-FR-EVTS: `listen` for an event that names no project and that both this
 * computer and a remote environment send, such as a change of a setting. The
 * sender chooses the windows, so this window hears its own side alone.
 */
export function listenHere<T>(event: string, handler: EventCallback<T>): Promise<UnlistenFn> {
  const label = ownLabel();
  return label === null ? listen<T>(event, handler) : listen<T>(event, handler, { target: label });
}

/**
 * PWN-FR-AINZ: `listen` for an event of one project. The backend puts the id of
 * the project in the `projectId` field of the payload. An event with the id of
 * another project is dropped, so no project window applies the event of
 * another project. An event with no id, and a window with no project, pass.
 */
export function listenProject<T>(
  event: string,
  handler: EventCallback<T>,
): Promise<UnlistenFn> {
  return listen<T>(event, (ev) => {
    const own = getWindowProjectId();
    const payload = ev.payload as { projectId?: unknown } | null;
    const sent =
      payload !== null && typeof payload === "object" ? payload.projectId : undefined;
    if (own !== null && typeof sent === "string" && sent !== own) return;
    handler(ev);
  });
}
