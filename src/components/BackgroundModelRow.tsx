/**
 * The model for the work that no author waits for
 * (`specifications/ui/AGT-agents.md` AGT-FR-RBIH), in the section **Gerald**.
 */
import { useCallback, useState } from "react";

import * as api from "../api";
import { logWarn } from "../logging";
import { notifyAgentRegistryChanged } from "../state/agentRegistry";
import type { AiApiCatalog, DefaultAgent, ProjectModel } from "../types";
import { agentErrorMessage } from "./Agents";
import { customReasoningOptions, modelSelectOptions } from "./aiApiCustom";
import { reasoningChoiceFor, reasoningOptions, reasoningValue } from "./AiIntegrations";
import { FilterableSelect } from "./FilterableSelect";
import { CUSTOM_PROVIDER_DEFAULT_LABEL } from "./PersonaFields";
import { SettingsCard, SettingsError, SettingsRow } from "./settings/SettingsRow";

const SAME = "";

export function BackgroundModelRow({ found, catalog }: { found: DefaultAgent; catalog: AiApiCatalog | null }) {
  const chosen = found.backgroundModel ?? null;
  const [refusal, setRefusal] = useState<string | null>(null);
  const models = catalog?.models ?? [];
  const model = models.find((m) => m.id === chosen?.modelId) ?? null;
  const efforts =
    catalog?.provider === "custom" && model
      ? customReasoningOptions(CUSTOM_PROVIDER_DEFAULT_LABEL)
      : reasoningOptions(model);

  const save = useCallback((choice: ProjectModel | null) => {
    setRefusal(null);
    api
      .saveDefaultBackgroundModel(choice)
      .then(notifyAgentRegistryChanged)
      .catch((e) => {
        logWarn(["frontend"], "the background model was not saved", { error: String(e) });
        setRefusal(agentErrorMessage(e));
      });
  }, []);

  const notServed = chosen && !model;
  return (
    <SettingsCard testId="background-model">
      <SettingsRow
        setting="global/gerald:background-model"
        labelId="background-model-label"
        below={
          refusal ? (
            <SettingsError>{refusal}</SettingsError>
          ) : (
            notServed && (
              <p className="t-ui-sm t-muted" data-testid="background-model-missing">
                The active AI API provider does not offer {chosen.modelId}, so this work uses the model of Gerald.
              </p>
            )
          )
        }
      >
        <FilterableSelect
          label="Model for background work"
          testId="background-model-select"
          options={[
            { id: SAME, label: "Same as Gerald" },
            ...modelSelectOptions(catalog?.provider ?? null, models),
          ]}
          value={model ? model.id : SAME}
          onChange={(modelId) => save(modelId === SAME ? null : { modelId, reasoning: null })}
        />
        {chosen && model && efforts && (
          <FilterableSelect
            label="Reasoning for background work"
            testId="background-model-reasoning"
            options={efforts}
            value={reasoningValue(chosen.reasoning ?? null)}
            onChange={(id) => save({ modelId: model.id, reasoning: reasoningChoiceFor(id) })}
          />
        )}
      </SettingsRow>
    </SettingsCard>
  );
}
