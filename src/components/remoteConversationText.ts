/** The texts of remote agents in conversations (`RAS-remote-agents-settings.md`). */
import type { RemoteConversationLevel, RemoteConversationReason } from "../types";

export const LEVEL_LABEL: Record<RemoteConversationLevel, string> = {
  talk: "Talk",
  read: "Read",
  propose: "Propose",
};

/** RAS-FR-ZNPK */
export const LEVEL_SENTENCE: Record<RemoteConversationLevel, string> = {
  talk: "Answers, asks you questions, and shows panels.",
  read: "Also searches and reads the project.",
  propose: "Also proposes changes that you accept or reject.",
};

/** RAS-FR-JPGK: why a remote agent can not answer, in words. */
export const CONVERSATION_REASON_TEXT: Record<RemoteConversationReason, string> = {
  address_untrusted: "The address is not trusted on this computer.",
  untrusted_host: "This agent is on a host that you have not trusted.",
  needs_token: "This agent needs a token.",
  auth_unsupported: "This agent needs a sign-in method other than a bearer token.",
  not_listed: "The address no longer lists this agent.",
  no_agui: "This agent offers no AG-UI interface.",
  agui_version_unsupported: "This agent does not offer version 1 of AG-UI.",
  invalid_agui_url: "The agent names an AG-UI address that Synthesis cannot use.",
  card_unreadable: "The card of this agent could not be read.",
  not_read: "Synthesis did not read the card of this agent yet.",
  nickname_taken: "Another agent has this nickname.",
};

/** RAS-FR-XOPP */
export const NOT_SAVED_TEXT = "Select Save to turn this on.";

/** RAS-FR-DESE */
export const NICKNAME_REQUIRED_TEXT = "A nickname is required.";

/** The longest nickname that the backend takes (AGR-FR-04). */
const NICKNAME_MAX = 64;

/** RAS-FR-DESE: a valid nickname that is made from the name of a card. */
export function nicknameFrom(cardName: string): string {
  const words = cardName.toLowerCase().match(/[\p{L}\p{M}\p{N}]+/gu) ?? [];
  const name = [...words.join("-")].slice(0, NICKNAME_MAX).join("").replace(/-$/, "");
  // `@all` addresses every agent.
  return name === "all" ? "all-agent" : name;
}

/** RAS-FR-BYBM: the reasons that a card can not be turned on. */
export const NO_INTERFACE_REASONS: ReadonlySet<RemoteConversationReason> = new Set([
  "no_agui",
  "agui_version_unsupported",
  "invalid_agui_url",
]);
