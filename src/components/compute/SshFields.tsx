/** The fields of an SSH host (RXU-FR-FORM, RXU-FR-SECR). */
import { useWindowHost } from "../../state/windowHost";
import { SshHostFields } from "../hosts/SshHostFields";
import type { KindFieldsProps } from "./formFields";

export function SshFields({ input, patch, provider, jumpHosts }: KindFieldsProps) {
  return (
    <SshHostFields
      value={{
        host: input.host,
        port: input.port,
        user: input.user,
        auth: input.auth ?? "stored_key",
        keyPath: input.keyPath ?? "",
        jumpHostId: input.jumpHostId ?? null,
        proxyCommand: input.proxyCommand ?? null,
        secret: input.secret ?? "",
        passphrase: input.passphrase ?? "",
      }}
      onChange={patch}
      from={useWindowHost()}
      jumpHosts={jumpHosts.filter((host) => host.id !== provider?.id)}
      storedHint={
        provider ? `Stored: ${provider.maskedHint}. Leave empty to keep it.` : undefined
      }
    />
  );
}
