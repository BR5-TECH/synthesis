/**
 * Addresses that are not encrypted (`../specifications/core/RMA-remote-agents.md`
 * RMA-FR-JKFE). `is_plain_remote` of the backend is the same rule, and both
 * read the cases in `plainHttp.cases.json`.
 */

/** RAS-FR-NRRS */
export const PLAIN_HTTP_WARNING =
  "http is not encrypted. Others on the network can read the messages and the token.";

/** PAS-FR-RLAE: the same for an endpoint that can also use `ws`. */
export const PLAIN_ENDPOINT_WARNING =
  "This address is not encrypted. Others on the network can read the messages and the token.";

/** Whether `url` uses `http` or `ws` to a host that is not this computer. */
export function isPlainRemote(url: string): boolean {
  let parsed: URL;
  try {
    parsed = new URL(url.trim());
  } catch {
    return false;
  }
  if (parsed.protocol !== "http:" && parsed.protocol !== "ws:") return false;
  const host = parsed.hostname;
  return host !== "localhost" && host !== "[::1]" && !/^127\.\d+\.\d+\.\d+$/.test(host);
}
