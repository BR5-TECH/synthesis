/**
 * A new sign-in of a provider with the settings that it has
 * (`../../../specifications/ui/RXU-remote-execution-ui.md` RXU-FR-GEYG,
 * RXU-FR-ORPT). The row, the act beside a failure, and the toast use it.
 */
import * as api from "../../api";
import type { ComputeProvider, ComputeSignIn } from "../../types/compute";
import { initialInput } from "./formFields";

export type SignIn = (startUrl: string, region: string) => Promise<ComputeSignIn | null>;

/** `null` where the sign-in did not complete. A refusal of the save rejects. */
export async function signInAgain(
  provider: ComputeProvider,
  signIn: SignIn,
): Promise<ComputeProvider | null> {
  const { aws } = provider;
  if (!aws) return null;
  const done = await signIn(aws.startUrl, aws.ssoRegion);
  if (!done) return null;
  return api.saveComputeProvider({
    ...initialInput(provider.kind, provider),
    signInId: done.signInId,
  });
}
