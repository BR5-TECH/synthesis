/** The fields of a Hetzner provider (RXU-FR-FORM, RXU-FR-SECR). */
import { TextField, type KindFieldsProps } from "./formFields";

export function HetznerFields({ input, patch, provider }: KindFieldsProps) {
  return (
    <>
      <TextField
        label="API token"
        secret
        value={input.secret ?? ""}
        placeholder={
          provider ? `Stored: ${provider.maskedHint}. Leave empty to keep it.` : undefined
        }
        onChange={(secret) => patch({ secret })}
      />
      <div className="compute-form__row">
        <TextField
          label="Location"
          value={input.location}
          onChange={(location) => patch({ location })}
        />
        <TextField label="Image" value={input.image} onChange={(image) => patch({ image })} />
      </div>
    </>
  );
}
