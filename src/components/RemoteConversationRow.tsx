/**
 * The conversation settings of one card (`RAS-remote-agents-settings.md`
 * RAS-FR-BYBM to RAS-FR-NKJP). The row writes nothing itself: each action is a
 * callback of the section. A refusal shows under the row and changes nothing.
 */
import { useRef, useState } from "react";

import type {
  RemoteAgentAddress,
  RemoteConversation,
  RemoteConversationLevel,
  RemoteConversationSetting,
} from "../types";
import {
  CONVERSATION_REASON_TEXT,
  LEVEL_LABEL,
  LEVEL_SENTENCE,
  NICKNAME_REQUIRED_TEXT,
  nicknameFrom,
  NO_INTERFACE_REASONS,
  NOT_SAVED_TEXT,
} from "./remoteConversationText";

export interface ConversationActions {
  onSave: (
    conversation: RemoteConversation,
    setting: RemoteConversationSetting,
    refused: (text: string) => void,
  ) => Promise<boolean>;
  onAccept: (conversation: RemoteConversation, refused: (text: string) => void) => void;
  onTrust: (host: string, origin: string | null, opener: HTMLElement) => void;
}

/** RAS-FR-JPGK: a call is not blocked for it, because the AG-UI address can still answer. */
const UNANSWERED_TEXT = "The address did not answer at the last read.";

type Draft = Partial<Omit<RemoteConversationSetting, "enabled">>;

export function RemoteConversationRow({
  conversation,
  addressError,
  actions,
}: {
  conversation: RemoteConversation;
  /** The failure of the last read of the address, or `null`. */
  addressError: RemoteAgentAddress["error"];
  actions: ConversationActions;
}) {
  const { cardName, enabled, reason, origin, effectiveLevel } = conversation;
  // The switch opens the fields. Only `Save` turns the card on.
  const [opened, setOpened] = useState(false);
  // What the author typed and did not save. The rest follows the stored record.
  const [draft, setDraft] = useState<Draft>({});
  const [error, setError] = useState<string | null>(null);
  const levelSelect = useRef<HTMLSelectElement>(null);
  const on = enabled || opened;
  const nickname = draft.nickname ?? (conversation.nickname || nicknameFrom(cardName));
  const title = draft.title ?? conversation.title;
  const level = draft.level ?? conversation.level;

  const save = (setting: RemoteConversationSetting) => {
    setError(null);
    void actions.onSave(conversation, setting, setError).then((saved) => {
      if (!saved) return;
      setOpened(false);
      setDraft({});
    });
  };

  const toggle = (next: boolean) => {
    setError(null);
    setOpened(next);
    if (next) return;
    setDraft({});
    // RAS-FR-NKJP: off saves at once and keeps the stored values.
    if (enabled) {
      const { nickname, title, level } = conversation;
      save({ enabled: false, nickname, title, level });
    }
  };

  return (
    <li className="remote-conversation" data-testid="remote-conversation">
      <div className="remote-conversation__head">
        <span className="remote-agent__name">{cardName}</span>
        <label className="remote-conversation__switch">
          Use in conversations
          <input
            type="checkbox"
            role="switch"
            className="set-switch"
            aria-label={`Use in conversations: ${cardName}`}
            checked={on}
            // A card that is on already can always be turned off.
            disabled={!on && !!reason && NO_INTERFACE_REASONS.has(reason)}
            onChange={(event) => toggle(event.target.checked)}
          />
        </label>
      </div>
      <p className="remote-agent__reason" data-testid="remote-conversation-state">
        {reason ? CONVERSATION_REASON_TEXT[reason] : addressError ? UNANSWERED_TEXT : "Ready"}
      </p>
      {reason === "untrusted_host" && origin && (
        <button
          type="button"
          className="btn btn--default btn--sm remote-agent__trust"
          onClick={(event) => actions.onTrust(origin, origin, event.currentTarget)}
        >
          Trust {origin}…
        </button>
      )}
      {on && (
        <form
          className="remote-conversation__form"
          onSubmit={(event) => {
            event.preventDefault();
            if (nickname) save({ enabled: true, nickname, title, level });
          }}
        >
          <label className="remote-conversation__field">
            Nickname
            <input
              className="input input--sm"
              aria-label={`Nickname of ${cardName}`}
              value={nickname}
              onChange={(event) => setDraft({ ...draft, nickname: event.target.value })}
            />
          </label>
          <label className="remote-conversation__field">
            Title
            <input
              className="input input--sm"
              aria-label={`Title of ${cardName}`}
              value={title}
              onChange={(event) => setDraft({ ...draft, title: event.target.value })}
            />
          </label>
          <label className="remote-conversation__field remote-conversation__field--level">
            Permission level
            <select
              ref={levelSelect}
              className="select select--sm"
              aria-label={`Permission level of ${cardName}`}
              value={level}
              onChange={(event) =>
                setDraft({ ...draft, level: event.target.value as RemoteConversationLevel })
              }
            >
              {Object.entries(LEVEL_LABEL).map(([value, label]) => (
                <option key={value} value={value}>
                  {label}
                </option>
              ))}
            </select>
          </label>
          <button
            type="submit"
            className="btn btn--default btn--sm"
            aria-label={`Save ${cardName}`}
            disabled={!nickname}
          >
            Save
          </button>
          <p className="remote-conversation__sentence">{LEVEL_SENTENCE[level]}</p>
          {(!nickname || !enabled) && (
            <p className="remote-conversation__sentence" role="status">
              {nickname ? NOT_SAVED_TEXT : NICKNAME_REQUIRED_TEXT}
            </p>
          )}
        </form>
      )}
      {on && effectiveLevel !== conversation.level && (
        <div className="remote-conversation__accept">
          <span>This computer allows {LEVEL_LABEL[effectiveLevel]} only.</span>
          <button
            type="button"
            className="btn btn--default btn--sm"
            aria-label={`Accept ${LEVEL_LABEL[conversation.level]} for ${cardName}`}
            onClick={() => {
              setError(null);
              // The button goes away, so the keyboard focus goes to the level.
              levelSelect.current?.focus();
              actions.onAccept(conversation, setError);
            }}
          >
            Accept {LEVEL_LABEL[conversation.level]}
          </button>
        </div>
      )}
      {error && (
        <p className="remote-conversation__error" role="alert">
          {error}
        </p>
      )}
    </li>
  );
}
