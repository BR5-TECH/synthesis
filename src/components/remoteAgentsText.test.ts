import { expect, it } from "vitest";

import type { RemoteAgentAddress } from "../types";
import { addressState, commandError } from "./remoteAgentsText";
import { nicknameFrom } from "./remoteConversationText";

it.each([
  { hasToken: false, error: "rejected", text: "The address needs a token" },
  { hasToken: true, error: "rejected", text: "The address refused the token" },
  { hasToken: true, error: "redirected", text: "The address redirects to another address" },
  { hasToken: true, error: null, text: "Trusted" },
] as const)("RAS-FR-TBOX: $error with token $hasToken is $text", ({ hasToken, error, text }) => {
  const address = { trust: "trusted", reading: false, hasToken, error } as RemoteAgentAddress;
  expect(addressState(address).text).toBe(text);
});

it.each([
  ["Report Writer", "report-writer"],
  ["  a@b (v2)  ", "a-b-v2"],
  ["All", "all-agent"],
  ["Übersetzer", "übersetzer"],
  ["★", ""],
  [`${"a".repeat(63)} bcd`, "a".repeat(63)],
])("RAS-FR-DESE: the nickname made from %s", (name, nickname) => {
  expect(nicknameFrom(name)).toBe(nickname);
});

it.each([
  ["duplicate_url", "This address is in the list already."],
  ["token_malformed", "That is not a token. Paste the token without spaces or line breaks."],
  ["keychain_unavailable", "The secure storage of this computer is not available."],
])("RAS-FR-MVKP: the refusal %s in words", (code, text) => {
  expect(commandError(code)).toBe(text);
});
