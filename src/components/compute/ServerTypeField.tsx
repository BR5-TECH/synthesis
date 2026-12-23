/**
 * The server type of a Hetzner provider (RXU-FR-PKDG). The vendor's list needs
 * a token, stored or just entered. With no list, the type is text.
 */
import { useEffect, useId, useState } from "react";

import * as api from "../../api";
import { logDebug } from "../../logging";
import type { ProviderKind, ServerType } from "../../types/compute";
import { computeErrorCode, formatHourly } from "./computeText";

interface ServerTypeFieldProps {
  kind: ProviderKind;
  providerId: string | null;
  /** The token in the form. Empty where the stored one is used. */
  secret: string;
  location: string;
  value: string;
  onChange: (serverType: string) => void;
}

export function ServerTypeField(props: ServerTypeFieldProps) {
  const { kind, providerId, location, value, onChange } = props;
  const secret = props.secret.trim();
  const id = useId();
  const [types, setTypes] = useState<ServerType[]>([]);
  const [reading, setReading] = useState(false);

  const read = async (token: string) => {
    if (!token && !providerId) return;
    setReading(true);
    try {
      setTypes(await api.listComputeServerTypes(kind, providerId, token || null));
    } catch (reason) {
      logDebug(["frontend", "remote"], "server types not read", {
        code: computeErrorCode(reason),
      });
      setTypes([]);
    } finally {
      setReading(false);
    }
  };
  // The stored token gives the list at once. An entered token is read on the
  // press of the button, and not on each key.
  useEffect(() => {
    void read("");
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [providerId]);

  const here = types.flatMap((type) => {
    const place = type.locations.find((entry) => entry.name === location.trim());
    return place ? [{ type, place }] : [];
  });
  const listed = here.some(({ type }) => type.name === value);

  return (
    <div className="docker-field">
      <label className="t-label" htmlFor={id}>
        Server type
      </label>
      {here.length > 0 ? (
        <select id={id} className="input" value={value} onChange={(e) => onChange(e.target.value)}>
          {!listed && <option value={value}>{value} (not in this location)</option>}
          {here.map(({ type, place }) => (
            <option key={type.name} value={type.name} disabled={!place.offered}>
              {`${type.name}: ${type.architecture}, ${type.cores} CPU, ${type.memoryGb} GB, ${formatHourly(place.hourly, type.currency)}${place.offered ? "" : " (not available)"}`}
            </option>
          ))}
        </select>
      ) : (
        <input
          id={id}
          className="input"
          value={value}
          onChange={(e) => onChange(e.target.value)}
        />
      )}
      {secret && (
        <button
          type="button"
          className="btn btn--ghost btn--sm"
          aria-disabled={reading}
          onClick={() => {
            if (!reading) void read(secret);
          }}
        >
          {reading ? "Reading the server types…" : "List the server types"}
        </button>
      )}
    </div>
  );
}
