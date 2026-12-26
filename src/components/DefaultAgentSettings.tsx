/**
 * The default agent in the Settings window
 * (`specifications/ui/AGT-agents.md` AGT-FR-HKEO, AGT-FR-ONKO, AGT-FR-XVNH,
 * AGT-FR-UEVE, AGT-FR-VKLU): the section **Gerald** of the Global group, and
 * the line of the model that Gerald uses in the open project.
 */
import { useCallback, useEffect, useState } from "react";

import * as api from "../api";
import { useActiveAiApiCatalog } from "../hooks/useActiveAiApiCatalog";
import { useAgentsChanged } from "../hooks/useAgentsChanged";
import { logWarn } from "../logging";
import { notifyAgentRegistryChanged, useAgentRegistryRevision } from "../state/agentRegistry";
import type { Agent, AiApiCatalog, DefaultAgent } from "../types";
import {
  agentErrorMessage,
  agentModelLine,
  availabilityFromCatalog,
  availabilityNote,
} from "./Agents";
import { modelSelectOptions } from "./aiApiCustom";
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

function DefaultAgentForm({ agent, catalog }: { agent: Agent; catalog: AiApiCatalog | null }) {
  const persona = usePersonaFields("builtin", agent, catalog);
  const [status, setStatus] = useState<"idle" | "saving" | "saved">("idle");
  const [error, setError] = useState<string | null>(null);

  const save = () => {
    setStatus("saving");
    setError(null);
    api
      .updateAgent("builtin", agent.id, { ...persona.draft(), nickname: agent.nickname })
      .then(() => {
        setStatus("saved");
        notifyAgentRegistryChanged();
      })
      .catch((e) => {
        setStatus("idle");
        setError(agentErrorMessage(e));
      });
  };

  return (
    <div
      className="set-card__block default-agent"
      data-testid="default-agent-form"
      onChange={() => setStatus("idle")}
    >
      {persona.fields}
      {error && <SettingsError testId="default-agent-error">{error}</SettingsError>}
      <div className="default-agent__save">
        <span role="status">{status === "saved" && "Saved"}</span>
        <button
          type="button"
          className="btn btn--primary btn--sm"
          disabled={!persona.valid || status === "saving"}
          onClick={save}
        >
          Save
        </button>
      </div>
    </div>
  );
}

/** AGT-FR-HKEO: the section **Gerald**. */
export function DefaultAgentSettings() {
  const { found, error } = useDefaultAgent();
  const active = useActiveAiApiCatalog(true);
  const note =
    found && active ? availabilityNote(availabilityFromCatalog(found.agent, active)) : "";
  return (
    <SettingsCard testId="default-agent">
      <div className="set-card__block">
        <p className="t-p">
          Gerald answers each comment that names nobody, on every surface of a project. Type
          another nickname with @ to ask somebody else.
        </p>
        {/* AGT-FR-VKLU */}
        {note && (
          <p className="default-agent__missing" data-testid="default-agent-missing">
            ⚠ Gerald can not answer yet. {note}
          </p>
        )}
      </div>
      {error && <SettingsError>{error}</SettingsError>}
      {!found && !error && <div className="set-empty set-loading">Loading…</div>}
      {found && active !== null && (
        // A provider change gives another list of models, so the form starts again.
        <DefaultAgentForm
          key={active.catalog?.provider ?? "none"}
          agent={found.agent}
          catalog={active.catalog}
        />
      )}
    </SettingsCard>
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
