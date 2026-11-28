/**
 * The voice of an agent in the persona editor (`AGT-agents.md` AGT-FR-DIVM,
 * AGT-FR-HXVQ, AGT-FR-MWOF): the voice, the speed, and the speaking style.
 */
import { SPEECH_STYLE_LIMIT, type VoiceProviderId } from "../types";
import { VoiceNamePicker } from "./VoiceNamePicker";
import { SPEED_CHOICES } from "./VoiceSpeechOptions";

export interface AgentVoiceValue {
  voice: string;
  /** Null for the provider's speed. */
  speedPercent: number | null;
  style: string;
}

export function AgentVoiceFields({
  value,
  voices,
  provider,
  providerUnreadable = false,
  onChange,
}: {
  value: AgentVoiceValue;
  /** The provider's voices, or null for free text (AGT-FR-DIVM). */
  voices: string[] | null | undefined;
  /** The active Voice AI provider, or null for none. */
  provider: VoiceProviderId | null;
  /** The active provider could not be read, so the fields stay disabled. */
  providerUnreadable?: boolean;
  onChange: (next: AgentVoiceValue) => void;
}) {
  const { voice } = value;
  const ready = provider !== null;
  return (
    <>
      {/* AGT-FR-DIVM, AGT-FR-HXVQ. */}
      {provider === "custom" ? (
        <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
          <VoiceNamePicker
            value={voice}
            defaultLabel="Provider default"
            liveName
            testId="agent-voice-picker"
            onChange={(name) => onChange({ ...value, voice: name })}
          />
          <span className="t-ui-sm t-muted">Optional.</span>
        </div>
      ) : (
        <label style={{ display: "flex", flexDirection: "column", gap: 4 }}>
          <span className="t-ui-sm">Voice</span>
          {voices ? (
            <select
              className="input"
              // The sticky footer covers the end of the card, so a focused control
              // scrolls clear of it.
              style={{ scrollMarginBottom: 72 }}
              data-testid="agent-voice"
              disabled={!ready}
              value={voice}
              onChange={(e) => onChange({ ...value, voice: e.target.value })}
            >
              <option value="">Provider default</option>
              {voice !== "" && !voices.includes(voice) && <option value={voice}>{voice}</option>}
              {voices.map((name) => (
                <option key={name} value={name}>
                  {name}
                </option>
              ))}
            </select>
          ) : (
            <input
              className="input"
              style={{ scrollMarginBottom: 72 }}
              data-testid="agent-voice"
              disabled={!ready}
              placeholder="Provider default"
              value={voice}
              onChange={(e) => onChange({ ...value, voice: e.target.value })}
            />
          )}
          <span className="t-ui-sm t-muted">Optional.</span>
        </label>
      )}

      {/* AGT-FR-MWOF. */}
      <div style={{ display: "flex", gap: 8 }}>
        <label style={{ display: "flex", flexDirection: "column", gap: 4, flex: "0 0 auto" }}>
          <span className="t-ui-sm">Voice speed</span>
          <select
            className="input"
            style={{ scrollMarginBottom: 72 }}
            data-testid="agent-voice-speed"
            disabled={!ready}
            value={value.speedPercent ?? ""}
            onChange={(e) =>
              onChange({
                ...value,
                speedPercent: e.target.value === "" ? null : Number(e.target.value),
              })
            }
          >
            <option value="">Provider default</option>
            {SPEED_CHOICES.map((choice) => (
              <option key={choice} value={choice}>
                {choice}%
              </option>
            ))}
          </select>
        </label>
        <label style={{ display: "flex", flexDirection: "column", gap: 4, flex: "1 1 auto" }}>
          <span className="t-ui-sm">Speaking style</span>
          <input
            className="input"
            style={{ scrollMarginBottom: 72 }}
            data-testid="agent-voice-style"
            disabled={!ready}
            maxLength={SPEECH_STYLE_LIMIT}
            placeholder="Provider default"
            value={value.style}
            onChange={(e) => onChange({ ...value, style: e.target.value })}
          />
        </label>
      </div>
      {providerUnreadable && (
        <span className="t-ui-sm t-muted" role="status" data-testid="agent-voice-provider-unreadable">
          The Voice AI provider could not be read, so the voice can not be changed now.
        </span>
      )}
    </>
  );
}
