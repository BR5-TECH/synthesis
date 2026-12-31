/** The texts of the Remote agents section (`RAS-remote-agents-settings.md`). */
import type {
  RemoteAgentAddress,
  RemoteAgentReadError,
  RemoteAgentReason,
} from "../types";

export const EMPTY_TEXT =
  "No remote agents yet. Add the address of an agent or of a catalog.";

/** RAS-FR-IDRM */
export const TRUST_SENTENCE =
  "Synthesis sends requests and your token for this address to this host.";

/** RAS-FR-FSGN */
export const AUTO_HAS_NO_EFFECT =
  "Send without asking has no effect on this computer while the address is not trusted.";

export const REASON_TEXT: Record<RemoteAgentReason, string> = {
  no_binding: "Synthesis does not speak a protocol binding that this agent offers.",
  protocol_version_unsupported: "This agent does not offer version 1 of the A2A protocol.",
  auth_unsupported: "This agent needs a sign-in method other than a bearer token.",
  needs_token: "Needs a token",
  untrusted_host: "This agent is on a host that you have not trusted.",
  invalid_interface_url: "The agent names an address that Synthesis cannot use.",
  no_a2a_card: "This record has no A2A agent card.",
  digest_mismatch: "The linked card does not agree with the digest in the record.",
  card_unreadable: "The card of this record could not be read.",
};

const READ_ERROR_TEXT: Record<RemoteAgentReadError, string> = {
  unreachable: "The address does not answer",
  rejected: "The address refused the token",
  tls_untrusted: "The certificate is not trusted",
  timed_out: "The address did not answer in time",
  redirected: "The address redirects to another address",
  not_a_catalog: "No agent card or list of cards",
};

export type AddressTone = "badge--ok" | "badge--warn" | "badge--danger" | "";

/** RAS-FR-TBOX: the state of one address, in words. */
export function addressState(address: RemoteAgentAddress): { text: string; tone: AddressTone } {
  if (address.trust === "untrusted") {
    return { text: "Not trusted on this computer", tone: "badge--warn" };
  }
  if (address.reading) return { text: "Reading…", tone: "" };
  if (address.error === "rejected" && !address.hasToken) {
    return { text: "The address needs a token", tone: "badge--warn" };
  }
  if (address.error) return { text: READ_ERROR_TEXT[address.error], tone: "badge--danger" };
  return { text: "Trusted", tone: "badge--ok" };
}

/** A refusal of a command, in words. */
export function commandError(code: string): string {
  switch (code) {
    case "invalid_url":
      return "Enter a full http or https address, with no user name, query, or fragment.";
    case "duplicate_url":
      return "This address is in the list already.";
    case "address_changed":
      return "The address changed. Read it again, then trust it.";
    case "address_untrusted":
      return "Trust the address first.";
    case "token_malformed":
      return "That is not a token. Paste the token without spaces or line breaks.";
    case "keychain_unavailable":
      return "The secure storage of this computer is not available.";
    case "no_project_open":
      return "Open a project first.";
    case "nickname_empty":
      return "A nickname is required.";
    case "nickname_invalid":
      return "A nickname cannot contain spaces or @.";
    case "nickname_reserved":
      return "“@all” addresses every agent on the project's roster.";
    case "nickname_taken":
      return "Another agent of this project has this nickname.";
    case "agent_not_found":
      return "This agent is not in the list now.";
    case "address_not_found":
      return "This address is not in the list now.";
    case "no_agui":
      return "This agent offers no AG-UI interface that Synthesis can use.";
    case "level_changed":
      return "The permission level changed. Read it again, then accept it.";
    default:
      return `The change failed: ${code}`;
  }
}
