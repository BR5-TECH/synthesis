/**
 * The computer that a text of this window means
 * (`../../specifications/ui/RNU-remote-environments-ui.md` RNU-FR-WHCH). In a
 * window of an environment, "this computer" would be the wrong one.
 */
import { windowEnvironment } from "./environmentAddress";
import { useEnvironmentName } from "./environments";

/** The name of the environment of this window, or `null` for this computer. */
export function useWindowHost(): string | null {
  const id = windowEnvironment();
  const name = useEnvironmentName(id);
  return id === null ? null : (name ?? "the host");
}

/** Where a key or a token that the author enters is kept. */
export function keptWhere(host: string | null): string {
  return host === null ? "in this machine's keychain" : `encrypted on ${host}`;
}
