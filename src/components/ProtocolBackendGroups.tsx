/**
 * The groups of the backend dialog below the Connection group
 * (`PAS-protocol-agent-settings.md` PAS-FR-UXBN through PAS-FR-PUWK).
 *
 * The groups keep one order for both protocols. A group that does not apply
 * to the protocol renders one statement in its place (PAS layout notes).
 * Each control shows the stored value: a change goes to "update protocol
 * backend settings" at once, and a refused change keeps the stored value
 * (PAS-FR-NRDH).
 */
import { useEffect, useId, useState, type ReactNode } from "react";

import type {
  CodeExchange,
  GraduationStage,
  PermissionPolicy,
  ProtocolBackend,
  ProtocolBackendSettings,
} from "../types";
import { suggestedSkill } from "./protocolBackendForm";
import { causeWords, stageLabel } from "./protocolBackendText";

const STAGES: GraduationStage[] = ["work", "review"];

/** The groups whose change can be refused, each with its own refusal line. */
export type SettingsGroup = "name" | "stages" | "exchange" | "terminal" | "permissions";

/**
 * A change of settings, and the group whose line shows a refusal of it. It
 * resolves to whether the change was stored.
 */
export type ApplySettings = (
  group: SettingsGroup,
  settings: ProtocolBackendSettings,
) => Promise<boolean>;

/** One group of the dialog: a heading, then its content. */
export function Group({
  title,
  testId,
  disabled,
  children,
}: {
  title: string;
  testId: string;
  disabled?: boolean;
  children: ReactNode;
}) {
  return (
    <fieldset className="protocol-dialog__group" disabled={disabled} data-testid={testId}>
      <legend className="protocol-dialog__group-title">{title}</legend>
      {children}
    </fieldset>
  );
}

/** PAS-FR-NRDH: a refusal of a settings change, under its control. */
export function Refusal({ text }: { text: string | null | undefined }) {
  if (!text) return null;
  return (
    <p className="mcp-dialog__problem" role="alert" data-testid="protocol-dialog-refusal">
      {text}
    </p>
  );
}

/**
 * PAS-FR-UXBN / PAS-FR-GPCJ: what the last verification found. Nothing renders
 * before a verification.
 */
export function CapabilitiesGroup({ backend }: { backend: ProtocolBackend | null }) {
  if (!backend || (!backend.card && !backend.agent)) return null;
  const { card, agent } = backend;
  return (
    <Group title="Capabilities" testId="protocol-dialog-capabilities">
      {card && (
        <>
          <p className="protocol-dialog__facts" data-testid="protocol-dialog-card">
            <span className="protocol-dialog__agent-name">
              {card.name} {card.version}
            </span>{" "}
            · A2A {card.interface.protocolVersion} ·{" "}
            {card.streaming ? "streams" : "does not stream"}
          </p>
          {backend.warnings.includes("auth_scheme_mismatch") && (
            <p className="protocol-dialog__warning" data-testid="protocol-dialog-scheme-warning">
              The card asks for a sign-in that this backend does not send:{" "}
              {card.securitySchemeTypes.join(", ") || "an unnamed scheme"}.
            </p>
          )}
          {card.skills.length === 0 ? (
            <p className="t-ui-xs t-muted">The card names no skills.</p>
          ) : (
            <ul className="protocol-dialog__skills">
              {card.skills.map((skill) => (
                <li key={skill.id} className="protocol-dialog__skill" data-testid={`protocol-dialog-skill-${skill.id}`}>
                  <span className="protocol-dialog__skill-name">{skill.name}</span>
                  {skill.tags.map((tag) => (
                    <span key={tag} className="badge" aria-label={`tag ${tag}`}>
                      {tag}
                    </span>
                  ))}
                  {skill.description && (
                    <span className="protocol-dialog__skill-description">{skill.description}</span>
                  )}
                </li>
              ))}
            </ul>
          )}
        </>
      )}
      {agent && (
        <>
          <p className="protocol-dialog__facts" data-testid="protocol-dialog-agent">
            <span className="protocol-dialog__agent-name">
              {agent.title ?? agent.name}
              {agent.version ? ` ${agent.version}` : ""}
            </span>{" "}
            · ACP {agent.protocolVersion} ·{" "}
            {agent.resumeSession ? "can resume a session" : "cannot resume a session"}
          </p>
          {agent.authMethods.length > 0 && (
            <p className="t-ui-xs t-muted" data-testid="protocol-dialog-auth-methods">
              Sign-in methods, not used by Synthesis:{" "}
              {agent.authMethods.map((m) => m.name).join(", ")}
            </p>
          )}
        </>
      )}
    </Group>
  );
}

/** PAS-FR-YJTA: the suitability of a stage, in words. */
function SuitabilityWords({ backend, stage }: { backend: ProtocolBackend | null; stage: GraduationStage }) {
  if (!backend) return <span className="t-ui-xs t-muted">not verified</span>;
  const suitability = backend.suitability[stage];
  return (
    <span
      className={suitability.serves ? "protocol-dialog__suits protocol-dialog__suits--yes" : "protocol-dialog__suits"}
      data-testid={`protocol-dialog-suits-${stage}`}
    >
      {suitability.serves ? "✓ can run this stage" : causeWords(suitability.cause)}
    </span>
  );
}

/**
 * PAS-FR-YJTA / PAS-FR-SLNQ: one row for each stage. For A2A a select of the
 * card's skills, with a suggestion that is not bound until it is chosen. For
 * ACP a check box.
 */
export function StagesGroup({
  backend,
  protocol,
  refusal,
  apply,
}: {
  backend: ProtocolBackend | null;
  protocol: ProtocolBackend["protocol"];
  refusal: string | null | undefined;
  apply: ApplySettings;
}) {
  const id = useId();
  const change = (stage: GraduationStage, skillId: string | null, serve: boolean) => {
    if (!backend) return;
    const stages = { ...backend.stages, [stage]: serve ? { skillId } : null };
    void apply("stages", { stages });
  };
  return (
    <Group title="Stages" testId="protocol-dialog-stages" disabled={!backend}>
      {STAGES.map((stage) => {
        const binding = backend?.stages[stage] ?? null;
        const label = stageLabel(stage);
        if (protocol === "a2a") {
          const skills = backend?.card?.skills ?? [];
          const bound = binding?.skillId ?? "";
          const suggestion = bound === "" ? suggestedSkill(backend?.card ?? null, stage) : null;
          const ordered = suggestion
            ? [suggestion, ...skills.filter((s) => s.id !== suggestion.id)]
            : skills;
          return (
            <div key={stage} className="protocol-dialog__stage">
              <label className="mcp-dialog__label" htmlFor={`${id}-${stage}`}>
                {label}
              </label>
              <select
                id={`${id}-${stage}`}
                className="select"
                value={bound}
                data-testid={`protocol-dialog-stage-${stage}`}
                onChange={(event) =>
                  change(stage, event.target.value === "" ? null : event.target.value, event.target.value !== "")
                }
              >
                <option value="">Not used for this stage</option>
                {ordered.map((skill) => (
                  <option key={skill.id} value={skill.id}>
                    {suggestion?.id === skill.id ? `${skill.name} (suggested)` : skill.name}
                  </option>
                ))}
              </select>
              <SuitabilityWords backend={backend} stage={stage} />
            </div>
          );
        }
        return (
          <div key={stage} className="protocol-dialog__stage">
            <span className="mcp-dialog__label">{label}</span>
            <label className="mcp-dialog__radio">
              <input
                type="checkbox"
                checked={binding !== null}
                data-testid={`protocol-dialog-stage-${stage}`}
                aria-label={`Serve the ${label} stage`}
                onChange={(event) => change(stage, null, event.target.checked)}
              />
              Serve this stage
            </label>
            <SuitabilityWords backend={backend} stage={stage} />
          </div>
        );
      })}
      <Refusal text={refusal} />
    </Group>
  );
}

const EXCHANGE_CHOICES: { value: CodeExchange; label: string; line: string }[] = [
  {
    value: "served_workspace",
    label: "Served workspace",
    line: "Synthesis gives the agent the run's files and runs its commands in a container.",
  },
  {
    value: "git_branch",
    label: "Git branch",
    line: "The agent pushes to the project's GitHub remote with its own access.",
  },
];

/**
 * PAS-FR-CEZW / PAS-FR-AIRD: how code reaches the agent. A2A has one way, so
 * it reads as a statement.
 */
export function CodeExchangeGroup({
  backend,
  protocol,
  refusal,
  terminalRefusal,
  apply,
}: {
  backend: ProtocolBackend | null;
  protocol: ProtocolBackend["protocol"];
  refusal: string | null | undefined;
  terminalRefusal: string | null | undefined;
  apply: ApplySettings;
}) {
  const id = useId();
  const stored = backend?.workspaceImage ?? "";
  const [image, setImage] = useState(stored);
  // A stored value that changes resets the typed one.
  useEffect(() => setImage(stored), [stored]);

  if (protocol === "a2a") {
    return (
      <Group title="Code exchange" testId="protocol-dialog-exchange" disabled={!backend}>
        <p className="t-ui-sm protocol-dialog__statement" data-testid="protocol-dialog-exchange-statement">
          Git branch. The agent pushes to a branch on the project's GitHub remote and needs its own
          access to it.
        </p>
      </Group>
    );
  }
  const exchange = backend?.codeExchange ?? "served_workspace";
  const remote = backend !== null && backend.transport !== "acp_stdio";
  const commitImage = () => {
    if (!backend || image.trim() === stored) return;
    // PAS-FR-NRDH: a refused change keeps the previous value.
    void apply("terminal", { workspaceImage: image.trim() }).then((ok) => {
      if (!ok) setImage(stored);
    });
  };
  return (
    <Group title="Code exchange" testId="protocol-dialog-exchange" disabled={!backend}>
      <div className="protocol-dialog__choices" role="radiogroup" aria-label="Code exchange">
        {EXCHANGE_CHOICES.map((choice) => (
          <label key={choice.value} className="protocol-dialog__choice">
            <input
              type="radio"
              name={`${id}-exchange`}
              value={choice.value}
              checked={exchange === choice.value}
              onChange={() => {
                if (backend) void apply("exchange", { codeExchange: choice.value });
              }}
            />
            <span className="protocol-dialog__choice-text">
              <span className="t-ui-sm">{choice.label}</span>
              <span className="t-ui-xs t-muted">{choice.line}</span>
            </span>
          </label>
        ))}
      </div>
      <Refusal text={refusal} />
      {remote && exchange === "served_workspace" && (
        <div className="mcp-dialog__field protocol-dialog__terminal">
          <label className="mcp-dialog__label" htmlFor={`${id}-terminal`}>
            Terminal image
          </label>
          <div className="mcp-dialog__control">
            <input
              id={`${id}-terminal`}
              className="input input--mono"
              value={image}
              spellCheck={false}
              data-testid="protocol-dialog-terminal-image"
              onChange={(event) => setImage(event.target.value)}
              onBlur={commitImage}
              onKeyDown={(event) => {
                if (event.key === "Enter") commitImage();
              }}
            />
            <p className="t-ui-xs t-muted mcp-dialog__hint">
              An empty field gives the agent no terminal.
            </p>
            <Refusal text={terminalRefusal} />
          </div>
        </div>
      )}
    </Group>
  );
}

const PERMISSION_CHOICES: { value: PermissionPolicy; label: string; line: string }[] = [
  {
    value: "ask_author",
    label: "Ask me",
    line: "Each request waits in the run for an answer.",
  },
  {
    value: "allow_in_scope",
    label: "Allow within the run",
    line: "Each request is approved, and you review the result.",
  },
];

/** PAS-FR-PUWK: who answers the agent's permission requests. */
export function PermissionsGroup({
  backend,
  protocol,
  refusal,
  apply,
}: {
  backend: ProtocolBackend | null;
  protocol: ProtocolBackend["protocol"];
  refusal: string | null | undefined;
  apply: ApplySettings;
}) {
  const id = useId();
  if (protocol === "a2a") {
    return (
      <Group title="Permissions" testId="protocol-dialog-permissions" disabled={!backend}>
        <p className="t-ui-sm protocol-dialog__statement" data-testid="protocol-dialog-permissions-statement">
          A2A agents send no permission requests.
        </p>
      </Group>
    );
  }
  const policy = backend?.permissionPolicy ?? "ask_author";
  return (
    <Group title="Permissions" testId="protocol-dialog-permissions" disabled={!backend}>
      <div className="protocol-dialog__choices" role="radiogroup" aria-label="Permissions">
        {PERMISSION_CHOICES.map((choice) => (
          <label key={choice.value} className="protocol-dialog__choice">
            <input
              type="radio"
              name={`${id}-permissions`}
              value={choice.value}
              checked={policy === choice.value}
              onChange={() => {
                if (backend) void apply("permissions", { permissionPolicy: choice.value });
              }}
            />
            <span className="protocol-dialog__choice-text">
              <span className="t-ui-sm">{choice.label}</span>
              <span className="t-ui-xs t-muted">{choice.line}</span>
            </span>
          </label>
        ))}
      </div>
      <Refusal text={refusal} />
    </Group>
  );
}
