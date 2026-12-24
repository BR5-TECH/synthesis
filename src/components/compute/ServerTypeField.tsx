/**
 * The server type of a provider that makes VMs (RXU-FR-PKDG). The vendor's list
 * needs a credential, stored or just given. With no list, or for a type that it
 * does not hold, the type is text.
 */
import { useEffect, useId, useRef, useState } from "react";

import * as api from "../../api";
import { logDebug } from "../../logging";
import type { ComputeProviderInput, ServerType } from "../../types/compute";
import { computeErrorCode, formatHourly } from "./computeText";

/** The option that opens the text field. No vendor has a type of this name. */
const OTHER = "\u2026";
const AWS_REGION = /^[a-z]{2}(-[a-z]+)+-\d$/;

interface ServerTypeFieldProps {
  input: ComputeProviderInput;
  /** The provider has a stored credential. */
  saved: boolean;
  onChange: (serverType: string) => void;
}

export function ServerTypeField({ input, saved, onChange }: ServerTypeFieldProps) {
  const { kind, serverType: value, aws, signInId } = input;
  const providerId = saved ? (input.id ?? null) : null;
  const location = input.location.trim();
  const secret = (input.secret ?? "").trim();
  const id = useId();
  const [types, setTypes] = useState<ServerType[]>([]);
  const [reading, setReading] = useState(false);
  const [other, setOther] = useState(false);
  /** The last read. The answer of an earlier one is not shown. */
  const latest = useRef(0);
  const isAws = kind === "aws";
  const label = isAws ? "Instance type" : "Server type";

  const read = async (token: string) => {
    if (!token && !signInId && !providerId) return;
    const turn = ++latest.current;
    setReading(true);
    let listed: ServerType[] = [];
    try {
      listed = await api.listComputeServerTypes(
        kind,
        providerId,
        token || null,
        isAws ? { location, aws, signInId } : undefined,
      );
    } catch (reason) {
      logDebug(["frontend", "remote"], "server types not read", {
        code: computeErrorCode(reason),
      });
    }
    if (turn !== latest.current) return;
    setTypes(listed);
    setReading(false);
  };

  // What the list depends on. Hetzner gives every location in one list. An
  // entered token is read on the press of the button, and not on each key.
  const place = isAws
    ? AWS_REGION.test(location) && aws?.accountId && aws.roleName
      ? [signInId, location, aws.accountId, aws.roleName].join(" ")
      : ""
    : "stored";
  useEffect(() => {
    if (place) void read("");
    return () => {
      latest.current += 1;
      setReading(false);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [providerId, place]);

  const here = types.flatMap((type) => {
    const offer = type.locations.find((entry) => entry.name === location);
    return offer ? [{ type, offer }] : [];
  });
  const listed = here.some(({ type }) => type.name === value);
  const option = ({ type, offer }: (typeof here)[number]) => (
    <option key={type.name} value={type.name} disabled={!offer.offered}>
      {`${type.name}: ${type.architecture}, ${type.cores} CPU, ${type.memoryGb} GB, ${formatHourly(offer.hourly, type.currency)}${offer.offered ? "" : " (not available)"}`}
    </option>
  );
  const sizes = [...new Set(here.map(({ type }) => type.cores))];

  return (
    <div className="docker-field">
      <label className="t-label" htmlFor={id}>
        {label}
      </label>
      {here.length > 0 && (
        <select
          id={id}
          className="input"
          value={other ? OTHER : value}
          onChange={(e) => {
            setOther(e.target.value === OTHER);
            if (e.target.value !== OTHER) onChange(e.target.value);
          }}
        >
          {!listed && !other && <option value={value}>{value} (not in this list)</option>}
          {isAws
            ? sizes.map((cores) => (
                <optgroup key={cores} label={`${cores} CPU`}>
                  {here.filter(({ type }) => type.cores === cores).map(option)}
                </optgroup>
              ))
            : here.map(option)}
          <option value={OTHER}>Another type</option>
        </select>
      )}
      {(here.length === 0 || other) && (
        <input
          id={here.length === 0 ? id : undefined}
          className="input"
          aria-label={here.length === 0 ? undefined : `Name of the ${label.toLowerCase()}`}
          spellCheck={false}
          value={value}
          onChange={(e) => onChange(e.target.value)}
        />
      )}
      {isAws && reading && (
        <p className="t-ui-xs" role="status">
          Reading the instance types and their prices…
        </p>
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
