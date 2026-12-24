/** The fields of a Hetzner provider (RXU-FR-FORM, RXU-FR-SECR, RXU-FR-PKDG). */
import { TextField, type KindFieldsProps } from "./formFields";
import { ServerTypeField } from "./ServerTypeField";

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
      <ServerTypeField
        input={input}
        saved={Boolean(provider)}
        onChange={(serverType) => patch({ serverType })}
      />
    </>
  );
}
