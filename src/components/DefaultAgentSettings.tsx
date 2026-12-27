/**
 * The default agent in the Settings window
 * (`specifications/ui/AGT-agents.md` AGT-FR-HKEO, AGT-FR-ONKO, AGT-FR-XVNH,
 * AGT-FR-RBIH, AGT-FR-UEVE, AGT-FR-VKLU): the section **Gerald** of the Global group, and
 * the line of the model that Gerald uses in the open project.
 */
import { useCallback, useEffect, useLayoutEffect, useState } from "react";

import * as api from "../api";
import { useActiveAiApiCatalog } from "../hooks/useActiveAiApiCatalog";
import { useAgentsChanged } from "../hooks/useAgentsChanged";
import type { DefaultAgentDraft } from "../hooks/useDefaultAgentDraft";
import { logWarn } from "../logging";
import { notifyAgentRegistryChanged, useAgentRegistryRevision } from "../state/agentRegistry";
import type { Agent, AgentDraft, AiApiCatalog, DefaultAgent } from "../types";
import {
  agentErrorMessage,
  agentModelLine,
  availabilityFromCatalog,
  availabilityNote,
} from "./Agents";
import { modelSelectOptions } from "./aiApiCustom";
import { BackgroundModelRow } from "./BackgroundModelRow";
import { FilterableSelect } from "./FilterableSelect";
import { usePersonaFields } from "./PersonaFields";
import { SettingsCard, SettingsError, SettingsRow } from "./settings/SettingsRow";

/** The stored default agent, read again after each change of an agent. */
function useDefaultAgent() {
  const [found, setFound] = useState<DefaultAgent | null>(null);
  const [error, setError] = useState<string | null>(null);
  const revision = useAgentRegistryRevision();
  useAgentsChanged();
  useEffect(() => {
    let live = true;
    api
      .loadDefaultAgent()
      .then((agent) => {
        if (!live) return;
        setFound(agent);
        setError(null);
      })
      .catch((e) => {
        logWarn(["frontend"], "the default agent could not be read", { error: String(e) });
        if (live) setError(agentErrorMessage(e));
      });
    return () => {
      live = false;
    };
  }, [revision]);
  return { found, error };
}

function DefaultAgentForm({
  agent,
  catalog,
  draft,
  onDiscard,
}: {
  agent: Agent;
  catalog: AiApiCatalog | null;
  draft: DefaultAgentDraft;
  onDiscard: () => void;
}) {
  const [edited, setEdited] = useState(draft.held() !== null);
  const [status, setStatus] = useState<"idle" | "saving" | "saved">("idle");
  const markEdited = () => {
    setEdited(true);
    setStatus((now) => (now === "saving" ? now : "idle"));
  };
  // The unsaved text of an earlier visit opens in the fields again.
  const [opened] = useState<Agent>(() => ({
    ...agent,
    ...draft.held()?.draft,
    card: agent.card,
  }));
  const persona = usePersonaFields("builtin", opened, catalog, markEdited);

  const current = { ...persona.draft(), nickname: agent.nickname };
  const key = JSON.stringify(current);
  const { hold } = draft;
  // Before `save` reads it: a layout effect runs before the next event.
  useLayoutEffect(() => {
    if (edited) hold({ id: agent.id, draft: JSON.parse(key) as AgentDraft });
  }, [edited, key, agent.id, hold]);

  const save = () => {
    if (status === "saving") return;
    // The Save of a form with no edit writes what the fields show.
    hold({ id: agent.id, draft: current });
    setStatus("saving");
    void draft.save().then((ok) => {
      setStatus(ok ? "saved" : "idle");
      if (ok && draft.held() === null) setEdited(false);
    });
  };

  return (
    <div
      className="set-card__block default-agent"
      data-testid="default-agent-form"
      onChange={markEdited}
    >
      {persona.fields}
      {draft.error && <SettingsError testId="default-agent-error">{draft.error}</SettingsError>}
      <div className="default-agent__save">
        <span role="status">{status === "saved" && "Saved"}</span>
        {edited && status !== "saving" && (
          <button type="button" className="btn btn--ghost btn--sm" onClick={onDiscard}>
            Discard changes
          </button>
        )}
        <button
          type="button"
          className="btn btn--primary btn--sm"
          disabled={!persona.valid}
          onClick={save}
        >
          Save
        </button>
      </div>
    </div>
  );
}

/** AGT-FR-HKEO: the section **Gerald**. */
export function DefaultAgentSettings({ draft }: { draft: DefaultAgentDraft }) {
  const { found, error } = useDefaultAgent();
  const [discards, setDiscards] = useState(0);
  const active = useActiveAiApiCatalog(true);
  const note =
    found && active ? availabilityNote(availabilityFromCatalog(found.agent, active)) : "";
  return (
    <>
      <SettingsCard testId="default-agent">
        {/* AGT-FR-VKLU */}
        {note && (
          <p className="set-card__block default-agent__missing" data-testid="default-agent-missing">
            ⚠ Gerald can not answer yet. {note}
          </p>
        )}
        {error && <SettingsError>{error}</SettingsError>}
        {!found && !error && <div className="set-empty set-loading">Loading…</div>}
        {found && active !== null && (
          // A provider change gives another list of models, so the form starts again.
          <DefaultAgentForm
            key={`${active.catalog?.provider ?? "none"}:${discards}`}
            agent={found.agent}
            catalog={active.catalog}
            draft={draft}
            onDiscard={() => {
              draft.hold(null);
              setDiscards((n) => n + 1);
            }}
          />
        )}
      </SettingsCard>
      {found && active !== null && <BackgroundModelRow found={found} catalog={active.catalog} />}
    </>
  );
}

const EVERYWHERE = "";

/** AGT-FR-UEVE: the model of Gerald in the open project. */
export function DefaultAgentProjectModel() {
  const { found, error } = useDefaultAgent();
  const active = useActiveAiApiCatalog(true);
  const catalog = active?.catalog ?? null;
  const [refusal, setRefusal] = useState<string | null>(null);

  const choose = useCallback((modelId: string) => {
    setRefusal(null);
    api
      .saveProjectDefaultModel(modelId === EVERYWHERE ? null : { modelId, reasoning: null })
      .then(notifyAgentRegistryChanged)
      .catch((e) => setRefusal(agentErrorMessage(e)));
  }, []);

  const everywhere = found ? agentModelLine(found.agent, catalog) : "";
  return (
    <SettingsCard testId="default-agent-project">
      <SettingsRow
        setting="project/agents:default-model"
        labelId="default-agent-project-label"
        below={(refusal ?? error) && <SettingsError>{refusal ?? error}</SettingsError>}
      >
        <FilterableSelect
          label="Gerald in this project"
          testId="default-agent-model"
          options={[
            {
              id: EVERYWHERE,
              label: everywhere ? `Same as everywhere (${everywhere})` : "Same as everywhere",
            },
            ...modelSelectOptions(catalog?.provider ?? null, catalog?.models ?? []),
          ]}
          value={found?.projectModel?.modelId ?? EVERYWHERE}
          onChange={choose}
        />
      </SettingsRow>
    </SettingsCard>
  );
}
