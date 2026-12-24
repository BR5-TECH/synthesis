/** The fields of an SSH host (RXU-FR-FORM, RXU-FR-SECR). */
import { useId } from "react";

import { NumberField, TextField, type KindFieldsProps } from "./formFields";

export function SshFields({ input, patch, provider }: KindFieldsProps) {
  const id = useId();
  return (
    <>
      <div className="compute-form__row">
        <TextField
          label="Host"
          value={input.host}
          placeholder="build.example.com"
          onChange={(host) => patch({ host })}
        />
        <NumberField label="Port" value={input.port} max={65535} onChange={(port) => patch({ port })} />
        <TextField
          label="User"
          value={input.user}
          placeholder="agent"
          onChange={(user) => patch({ user })}
        />
      </div>
      <div className="docker-field">
        <label className="t-label" htmlFor={id}>
          Private key
        </label>
        <textarea
          id={id}
          className="textarea input--mono compute-form__key"
          rows={4}
          spellCheck={false}
          value={input.secret ?? ""}
          placeholder={
            provider
              ? `Stored: ${provider.maskedHint}. Leave empty to keep it.`
              : "-----BEGIN OPENSSH PRIVATE KEY-----"
          }
          onChange={(e) => patch({ secret: e.target.value })}
        />
      </div>
      <TextField
        label="Passphrase"
        optional
        secret
        value={input.passphrase ?? ""}
        onChange={(passphrase) => patch({ passphrase })}
      />
    </>
  );
}
