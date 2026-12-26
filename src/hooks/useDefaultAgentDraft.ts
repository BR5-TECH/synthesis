/**
 * The edits of the section **Gerald** that are not saved yet
 * (`specifications/ui/AGT-agents.md` AGT-FR-ONKO). The Global group holds them,
 * so they stay while the author reads another section, and the close of the
 * window saves them (`SWN-settings-windows.md` SWN-FR-08).
 */
import { useEffect, useMemo, useRef, useState } from "react";

import * as api from "../api";
import { agentErrorMessage } from "../components/Agents";
import { logInfo, logWarn } from "../logging";
import { notifyAgentRegistryChanged } from "../state/agentRegistry";
import { registerSettingsSection } from "../state/settingsSweep";
import type { AgentDraft } from "../types";

export interface DefaultAgentEdit {
  id: string;
  draft: AgentDraft;
}

export interface DefaultAgentDraft {
  /** What the author typed and did not save, or null. */
  held: () => DefaultAgentEdit | null;
  hold: (edit: DefaultAgentEdit | null) => void;
  /** Write the held edit. Answers false, with `error` set, when it is refused. */
  save: () => Promise<boolean>;
  error: string | null;
}

const NO_MODEL = "Choose a model that the active AI API provider offers, or discard the changes.";

export function useDefaultAgentDraft(): DefaultAgentDraft {
  const edit = useRef<DefaultAgentEdit | null>(null);
  const writing = useRef<Promise<boolean> | null>(null);
  const [error, setError] = useState<string | null>(null);

  const actions = useMemo(() => {
    const write = async (): Promise<boolean> => {
      const own = edit.current;
      if (!own) return true;
      if (own.draft.modelId === "") {
        setError(NO_MODEL);
        return false;
      }
      setError(null);
      try {
        await api.updateAgent("builtin", own.id, own.draft);
        // Text that the author typed during the write is still an edit.
        if (edit.current === own) edit.current = null;
        logInfo(["frontend"], "the default agent was saved", {});
        notifyAgentRegistryChanged();
        return true;
      } catch (e) {
        logWarn(["frontend"], "the default agent was not saved", { error: String(e) });
        setError(agentErrorMessage(e));
        return false;
      }
    };
    return {
      held: () => edit.current,
      hold: (next: DefaultAgentEdit | null) => {
        edit.current = next;
        if (next === null) setError(null);
      },
      // SWN-FR-09: one write at a time, and the sweep waits for one in flight.
      save: () => {
        writing.current ??= write().finally(() => {
          writing.current = null;
        });
        return writing.current;
      },
    };
  }, []);

  useEffect(
    () =>
      registerSettingsSection({
        section: "global/gerald",
        pending: () => edit.current !== null || writing.current !== null,
        save: actions.save,
      }),
    [actions],
  );
  return { ...actions, error };
}
