/**
 * The fields that a persona of every scope has: the title, the model, the
 * reasoning, the instructions, the voice, and the skills
 * (`specifications/ui/AGT-agents.md` AGT-FR-12 to AGT-FR-18, AGT-FR-42,
 * AGT-FR-DIVM, AGT-FR-KVDA). The editor of a Personal and of a Project agent and
 * the section of the default agent (AGT-FR-HKEO) show the same ones.
 */
import { useEffect, useState } from "react";

import * as api from "../api";
import { logWarn } from "../logging";
import type { Agent, AgentDraft, AgentScope, AiApiCatalog, ModelOption, VoiceProviderId } from "../types";
import { AgentVoiceFields } from "./AgentVoiceFields";
import {
  CUSTOM_GATEWAY_ORIGIN,
  customReasoningOptions,
  modelSelectOptions,
  routeLabel,
} from "./aiApiCustom";
import {
  reasoningChoiceFor,
  reasoningDefaultNote,
  reasoningOptions,
  reasoningValue,
} from "./AiIntegrations";
import { FilterableSelect } from "./FilterableSelect";
import { SkillsSelector } from "./SkillsSelector";

/** AGT-FR-SOIO: the default entry of a Custom agent's reasoning selector. */
export const CUSTOM_PROVIDER_DEFAULT_LABEL = "Custom provider default";

/** AGT-FR-SOIO: what the default entry of a Custom agent does. */
export const CUSTOM_REASONING_NOTE =
  "The default uses the Custom provider's reasoning effort, or the model " +
  "default where it is unset. A level here overrides it for this agent only.";

/** What the fields hold, as the draft carries it. */
type PersonaDraft = Omit<AgentDraft, "nickname" | "card">;

/** The state of the fields of one persona. */
export function usePersonaFields(
  scope: AgentScope,
  agent: Agent | null,
  catalog: AiApiCatalog | null,
  /** The author changed a field that sends no DOM change event: a selector. */
  onSelect?: () => void,
) {
  const [title, setTitle] = useState(agent?.title ?? "");
  const models: ModelOption[] = catalog?.models ?? [];
  // AGT-FR-17: `null` means the author has not chosen yet. The model then
  // follows the agent's stored one, but only while the active provider offers
  // it; otherwise nothing is selected and nothing stored is rewritten.
  const [chosenModel, setChosenModel] = useState<string | null>(null);
  const storedOffered =
    !!agent && agent.modelId !== "" && models.some((m) => m.id === agent.modelId);
  const modelId =
    chosenModel !== null
      ? models.some((m) => m.id === chosenModel)
        ? chosenModel
        : ""
      : storedOffered && agent
        ? agent.modelId
        : "";
  const setModelId = (id: string) => setChosenModel(id);
  const [reasoning, setReasoning] = useState(reasoningValue(agent?.reasoning ?? null));
  const [instructions, setInstructions] = useState(agent?.instructions ?? "");
  // AGT-FR-DIVM: `undefined` until the list is read, and `null` is free text.
  const [voice, setVoice] = useState(agent?.voice ?? "");
  // AGT-FR-MWOF: null and "" mean the provider's values.
  const [voiceSpeed, setVoiceSpeed] = useState<number | null>(agent?.voiceSpeedPercent ?? null);
  const [voiceStyle, setVoiceStyle] = useState(agent?.voiceStyle ?? "");
  const [voices, setVoices] = useState<string[] | null | undefined>(undefined);
  // AGT-FR-DIVM, AGT-FR-HXVQ: the active Voice AI provider, or null for none.
  const [voiceProvider, setVoiceProvider] = useState<VoiceProviderId | null>(null);
  // The Voice AI provider could not be read: the voice fields say so, rather
  // than look as if no provider is set up.
  const [voiceProviderUnreadable, setVoiceProviderUnreadable] = useState(false);
  // AGT-FR-XGWD: a new agent selects no project skill; an existing one opens
  // on its stored selection.
  const [skills, setSkills] = useState<string[]>(agent?.skills ?? []);
  // AGT-FR-PQSM: a new agent turns no synthesis skill off; an existing one
  // opens on its stored opt-outs, the paths of other projects included.
  const [disabledSkills, setDisabledSkills] = useState<string[]>(agent?.disabledSkills ?? []);
  useEffect(() => {
    let cancelled = false;
    void api
      .listVoiceAiIntegrations()
      .then((list) => {
        if (!cancelled) setVoiceProvider(list.active);
      })
      .catch((error) => {
        logWarn(["frontend"], "voice ai provider could not be read", { error: String(error) });
        if (!cancelled) setVoiceProviderUnreadable(true);
      });
    void api
      .listVoiceAiVoices()
      .then((list) => {
        if (!cancelled) setVoices(list);
      })
      .catch(() => {
        if (!cancelled) setVoices(null);
      });
    return () => {
      cancelled = true;
    };
  }, []);
  const storedUnavailable =
    !!agent && agent.modelId !== "" && !storedOffered && modelId === "";
  const selectedModel = models.find((m) => m.id === modelId) ?? null;
  // AGT-FR-16: rendered only while a model is selected whose record declares
  // reasoning; `null` renders no row at all and the rows beneath close the gap.
  // AGT-FR-SOIO: on the Custom provider every model offers the fixed levels,
  // and the default entry is the provider's reasoning effort.
  const isCustom = catalog?.provider === "custom";
  const reasoningEntries =
    isCustom && selectedModel
      ? customReasoningOptions(CUSTOM_PROVIDER_DEFAULT_LABEL)
      : reasoningOptions(selectedModel);

  // AGT-FR-17: changing the model returns the reasoning selector to the
  // model-default entry when the new model cannot honour the previous choice.
  // This keeps the editor from ever holding a combination the backend would
  // reject. A model the active provider does not offer is never held (above).
  useEffect(() => {
    if (!reasoning) return;
    const allowed = reasoningEntries?.some((o) => o.id === reasoning) ?? false;
    if (!allowed) setReasoning("");
  }, [reasoning, reasoningEntries]);

  const draft = (): PersonaDraft => ({
    // AGT-FR-42: sent as typed. The trim that decides what is stored is the
    // registry's (AGR-FR-23), so the editor never disagrees with it about
    // what a title with stray whitespace became.
    title,
    modelId,
    instructions,
    voice,
    voiceSpeedPercent: voiceSpeed,
    voiceStyle,
    // AGT-FR-WTSR: a Personal agent never receives project skills, so its
    // editor sends none.
    skills: scope === "project" ? skills : [],
    // AGT-FR-JRWE: the opt-outs of either scope, with the stored paths that
    // this project does not hold kept as they are.
    disabledSkills,
    reasoning: reasoningChoiceFor(reasoning),
  });

  return {
    /** AGT-FR-14 / AGT-FR-17: a model of the active provider is chosen. */
    valid: catalog !== null && modelId !== "",
    draft,
    fields: (
      <>
      {/* AGT-FR-42: optional, validated by nothing, and never a reason the
          confirm action is disabled. It sits with the nickname because both say
          who this collaborator is, where the three below say what runs it. */}
      <label style={{ display: "flex", flexDirection: "column", gap: 4 }}>
        <span className="t-ui-sm">Title</span>
        <input
          className="input"
          data-testid="agent-title"
          value={title}
          onChange={(e) => setTitle(e.target.value)}
        />
        <span className="t-ui-sm t-muted">
          Optional. The role this agent takes — “UI/UX designer”, “Developer”.
        </span>
      </label>

      {/* AGT-FR-15: the same filterable selector both AI sections use, so
          choosing a model is the same act here as in Global settings. */}
      <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
        <span className="t-ui-sm">Model</span>
        <FilterableSelect
          label="Model"
          testId="agent-model"
          options={modelSelectOptions(catalog?.provider ?? null, models)}
          value={modelId}
          onChange={(id) => {
            setModelId(id);
            onSelect?.();
          }}
        />
        {/* AGT-FR-15: where the active provider is Custom, the list is said to
            come from the Custom gateway. */}
        {catalog?.provider === "custom" && (
          <span className="t-ui-sm t-muted" data-testid="agent-model-origin">
            {CUSTOM_GATEWAY_ORIGIN}
            {selectedModel ? ` · ${routeLabel(selectedModel)}` : ""}
          </span>
        )}
        {/* AGT-FR-17: the stored model is not rewritten until the author
            confirms, so the editor says why nothing is selected. */}
        {storedUnavailable && agent && (
          <span
            className="picker-error"
            data-testid="agent-model-unavailable"
          >
            The stored model ({agent.modelId}) is not offered by the active AI API
            provider. Choose another model to save this agent.
          </span>
        )}
      </div>

      {reasoningEntries && (
        <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
          <span className="t-ui-sm">Reasoning</span>
          <FilterableSelect
            label="Reasoning"
            testId="agent-reasoning"
            options={reasoningEntries}
            value={reasoning}
            onChange={(id) => {
              setReasoning(id);
              onSelect?.();
            }}
          />
          <span className="t-ui-sm t-muted" data-testid="agent-reasoning-note">
            {isCustom ? CUSTOM_REASONING_NOTE : reasoningDefaultNote(selectedModel)}
          </span>
        </div>
      )}

      <label style={{ display: "flex", flexDirection: "column", gap: 4 }}>
        <span className="t-ui-sm">Instructions</span>
        <textarea
          className="textarea"
          data-testid="agent-instructions"
          rows={5}
          value={instructions}
          onChange={(e) => setInstructions(e.target.value)}
        />
        <span className="t-ui-sm t-muted">Optional.</span>
      </label>

      <AgentVoiceFields
        value={{ voice, speedPercent: voiceSpeed, style: voiceStyle }}
        voices={voices}
        provider={voiceProvider}
        providerUnreadable={voiceProviderUnreadable}
        onChange={(next) => {
          setVoice(next.voice);
          setVoiceSpeed(next.speedPercent);
          setVoiceStyle(next.style);
          onSelect?.();
        }}
      />

      {/* AGT-FR-KVDA / AGT-FR-WTSR: the seventh control. */}
      <SkillsSelector
        scope={scope}
        selected={skills}
        onSelectedChange={setSkills}
        disabled={disabledSkills}
        onDisabledChange={setDisabledSkills}
      />
      </>
    ),
  };
}
