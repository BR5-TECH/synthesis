/**
 * The Agent card section of the persona editor
 * (`specifications/ui/AGT-agents.md` AGT-FR-ULTK … AGT-FR-YDLS).
 */
import { useEffect, useId, useState, type ChangeEvent } from "react";
import * as api from "../api";
import { logInfo, logWarn } from "../logging";
import type { Agent, AgentCardDraft, AgentScope } from "../types";
import { agentErrorMessage } from "./Agents";

/** AGR-FR-HXCD: the limits of a card, counted in characters. */
export const CARD_LIMITS = {
  name: 100,
  description: 600,
  skills: 8,
  skillName: 60,
  skillDescription: 200,
};

function draftOf(agent: Agent | null): AgentCardDraft | null {
  if (!agent?.card) return null;
  const { name, description, skills } = agent.card;
  return { name, description, skills: skills.map((skill) => ({ ...skill })) };
}

const keyOf = (card: AgentCardDraft | null): string => JSON.stringify(card);

/** Why a value cannot be saved, or "" where it can (AGT-FR-MZQI). */
function textProblem(value: string, limit: number, required: boolean): string {
  const trimmed = value.trim();
  if (required && !trimmed) return "Enter a name.";
  const length = [...trimmed].length;
  return length > limit ? `Use ${limit} characters or fewer. It has ${length}.` : "";
}

function cardIsValid(card: AgentCardDraft): boolean {
  return (
    !textProblem(card.name, CARD_LIMITS.name, true) &&
    !textProblem(card.description, CARD_LIMITS.description, false) &&
    card.skills.every(
      (skill) =>
        !textProblem(skill.name, CARD_LIMITS.skillName, true) &&
        !textProblem(skill.description, CARD_LIMITS.skillDescription, false),
    )
  );
}

export interface AgentCardEditing {
  /** Null where the editor has no card to show (a new agent). */
  card: AgentCardDraft | null;
  setCard: (card: AgentCardDraft) => void;
  /** What confirm sends: the card only where the author changed it. */
  draft: AgentCardDraft | null;
  valid: boolean;
  regenerating: boolean;
  failure: string;
  regenerate: () => void;
}

/**
 * The card state of one open editor. `latest` is the agent as last read, so a
 * card generated while the editor is open replaces fields the author did not
 * change (AGT-FR-YDLS).
 */
export function useAgentCardEditing(
  scope: AgentScope,
  agent: Agent | null,
  latest: Agent | undefined,
): AgentCardEditing {
  const [state, setState] = useState(() => {
    const card = draftOf(agent);
    return { base: card, card };
  });
  const [regenerating, setRegenerating] = useState(false);
  const [failure, setFailure] = useState("");

  const incomingKey = keyOf(draftOf(latest ?? null));
  useEffect(() => {
    const next = JSON.parse(incomingKey) as AgentCardDraft | null;
    if (!next) return;
    setState((held) => ({
      base: next,
      card: keyOf(held.card) === keyOf(held.base) ? next : held.card,
    }));
  }, [incomingKey]);

  const changed = keyOf(state.card) !== keyOf(state.base);

  const regenerate = () => {
    if (!agent || regenerating) return;
    setRegenerating(true);
    setFailure("");
    logInfo(["frontend"], "agent card regeneration requested", { scope });
    api
      .regenerateAgentCard(scope, agent.id)
      .then((saved) => {
        const card = draftOf(saved);
        if (card) setState({ base: card, card });
      })
      .catch((error) => {
        logWarn(["frontend"], "agent card could not be regenerated", {
          scope,
          error: String(error),
        });
        setFailure(agentErrorMessage(error));
      })
      .finally(() => setRegenerating(false));
  };

  return {
    card: state.card,
    setCard: (card) => setState((held) => ({ ...held, card })),
    draft: changed ? state.card : null,
    // A card the author did not change is not sent, so it cannot block a save.
    valid: !changed || !state.card || cardIsValid(state.card),
    regenerating,
    failure,
    regenerate,
  };
}

const column = { display: "flex", flexDirection: "column", gap: 4 } as const;

/** One card field, with the reason it cannot be saved beside it (AGT-FR-MZQI).
 * The reason stays outside the label, so the field keeps its name. */
function CardField({
  label,
  testId,
  rows,
  value,
  problem,
  onChange,
}: {
  label: string;
  testId?: string;
  /** A text area of this height; a one-line field without it. */
  rows?: number;
  value: string;
  problem: string;
  onChange: (value: string) => void;
}) {
  const problemId = useId();
  const field = {
    "data-testid": testId,
    value,
    "aria-invalid": problem !== "",
    "aria-describedby": problem ? problemId : undefined,
    onChange: (e: ChangeEvent<HTMLInputElement | HTMLTextAreaElement>) =>
      onChange(e.target.value),
  };
  return (
    <div style={column}>
      <label style={column}>
        <span className="t-ui-sm">{label}</span>
        {rows ? (
          <textarea className="textarea" rows={rows} {...field} />
        ) : (
          <input className="input" {...field} />
        )}
      </label>
      {problem && (
        <span id={problemId} className="picker-error">
          {problem}
        </span>
      )}
    </div>
  );
}

export function AgentCardFields({
  isNew,
  editing,
}: {
  isNew: boolean;
  editing: AgentCardEditing;
}) {
  const { card, setCard } = editing;

  if (isNew) {
    return (
      <span className="t-ui-sm t-muted" data-testid="agent-card-later">
        The agent card is made after you save the agent. Other agents read it to
        choose who gets a delegated task.
      </span>
    );
  }
  if (!card) return null;

  const setSkill = (index: number, next: Partial<AgentCardDraft["skills"][number]>) =>
    setCard({
      ...card,
      skills: card.skills.map((skill, i) => (i === index ? { ...skill, ...next } : skill)),
    });

  return (
    <fieldset
      data-testid="agent-card"
      style={{ ...column, gap: 10, border: 0, margin: 0, padding: 0, minWidth: 0 }}
    >
      <legend className="t-ui-sm" style={{ padding: 0, marginBottom: 6 }}>
        Agent card
      </legend>
      <span className="t-ui-sm t-muted">
        Other agents read this card to choose who gets a delegated task. Do not
        put a password or a key in it.
      </span>
      <CardField
        label="Card name"
        testId="agent-card-name"
        value={card.name}
        problem={textProblem(card.name, CARD_LIMITS.name, true)}
        onChange={(name) => setCard({ ...card, name })}
      />
      <CardField
        label="Card description"
        testId="agent-card-description"
        rows={3}
        value={card.description}
        problem={textProblem(card.description, CARD_LIMITS.description, false)}
        onChange={(description) => setCard({ ...card, description })}
      />

      {card.skills.map((skill, index) => (
        <div
          key={index}
          data-testid="agent-card-skill"
          style={{
            ...column,
            paddingLeft: 10,
            borderLeft: "2px solid var(--border-1)",
          }}
        >
          <CardField
            label={`Skill ${index + 1} name`}
            value={skill.name}
            problem={textProblem(skill.name, CARD_LIMITS.skillName, true)}
            onChange={(name) => setSkill(index, { name })}
          />
          <CardField
            label={`Skill ${index + 1} description`}
            rows={2}
            value={skill.description}
            problem={textProblem(skill.description, CARD_LIMITS.skillDescription, false)}
            onChange={(description) => setSkill(index, { description })}
          />
          <button
            type="button"
            className="btn btn--ghost btn--sm"
            style={{ alignSelf: "flex-start" }}
            aria-label={`Remove skill ${index + 1}`}
            onClick={() =>
              setCard({ ...card, skills: card.skills.filter((_, i) => i !== index) })
            }
          >
            Remove skill
          </button>
        </div>
      ))}

      <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
        <button
          type="button"
          className="btn btn--default btn--sm"
          disabled={card.skills.length >= CARD_LIMITS.skills}
          onClick={() =>
            setCard({ ...card, skills: [...card.skills, { name: "", description: "" }] })
          }
        >
          Add skill
        </button>
        <button
          type="button"
          className="btn btn--default btn--sm"
          data-testid="agent-card-regenerate"
          disabled={editing.regenerating}
          onClick={editing.regenerate}
        >
          {editing.regenerating ? "Regenerating…" : "Regenerate card"}
        </button>
      </div>
      <span className="t-ui-sm t-muted">
        Regenerate card makes a new card from the saved agent and replaces your
        edits.
      </span>
      {editing.failure && (
        <span className="picker-error" role="alert" data-testid="agent-card-failure">
          ✗ {editing.failure}
        </span>
      )}
    </fieldset>
  );
}
