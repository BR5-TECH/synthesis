/**
 * The host list: which computer to connect to
 * (`../../../specifications/ui/RNU-remote-environments-ui.md` RNU-FR-PUXI,
 * RNU-FR-WBQJ, RNU-FR-WAPS). A remote environment and an executor use it.
 */
import { useCallback, useEffect, useId, useMemo, useRef, useState, type ReactNode, type RefObject } from "react";

import type { TailscaleComputers } from "../../types";
import {
  hostInput,
  hostRows,
  isSignInComplete,
  matchingRows,
  NEW_HOST,
  parseHostText,
  ROWS_WITH_NO_FILTER,
  type HostChoice,
  type HostGroup,
  type HostRow,
  type HostSources,
  type SshFields,
} from "./hostModel";
import { SshSignInFields, SshWayFields } from "./SshHostFields";

const GROUPS: readonly [HostGroup, string][] = [
  ["laptop", "Where it came from"],
  ["environment", "Your environments"],
  ["saved", "Saved"],
  ["config", "From ~/.ssh/config"],
  ["tailnet", "From Tailscale"],
];

/** RNU-FR-WAPS: why the computers of the tailnet are not in the list. */
const TAILSCALE_NOTE: Partial<Record<TailscaleComputers["state"], string>> = {
  stopped: "Tailscale is not connected. Connect it to choose a computer of your tailnet.",
  needs_sign_in: "Tailscale needs a sign-in. Sign in to choose a computer of your tailnet.",
};

export interface HostPick {
  rows: readonly HostRow[];
  filter: string;
  setFilter: (filter: string) => void;
  /** The rows that match the filter. */
  shown: readonly HostRow[];
  /** The row that is selected. The author always sees it. */
  row: HostRow | null;
  /** The field of another host is open. */
  isOther: boolean;
  select: (key: string | null) => void;
  text: string;
  setText: (text: string) => void;
  fields: SshFields;
  change: (change: Partial<SshFields>) => void;
  /** What the author chose, or `null` while it is not complete. */
  choice: HostChoice | null;
}

/** `taken` says why a row cannot be chosen, where it cannot. */
export function useHostPick(
  sources: HostSources,
  taken: (row: HostRow) => string | null = () => null,
  /** The key of the row that is selected first. */
  first?: string,
): HostPick {
  const rows = useMemo(() => hostRows(sources), [sources]);
  /** `undefined` until the author selects something. */
  const [selected, select] = useState<string | null | undefined>(undefined);
  const [filter, setFilter] = useState("");
  const [text, setText] = useState("");
  const [fields, setFields] = useState(NEW_HOST);
  const shown = matchingRows(rows, filter);
  const isOther = selected === null || !rows.some((one) => !taken(one));
  // The first row that can be chosen is selected, so that one press is enough.
  const row = isOther
    ? null
    : (shown.find(({ key }) => key === (selected ?? first)) ??
      shown.find((one) => !taken(one)) ??
      null);
  const parsed = parseHostText(text);
  const other: HostChoice | null =
    parsed && isSignInComplete(fields)
      ? {
          kind: "new",
          name: parsed.host,
          input: hostInput(parsed.host, { ...fields, ...parsed }),
        }
      : null;
  return {
    rows,
    filter,
    setFilter,
    shown,
    row,
    isOther,
    select,
    text,
    // A list that arrives later does not take the field away.
    setText: (next) => {
      setText(next);
      select(null);
    },
    fields,
    change: (change) => setFields((prev) => ({ ...prev, ...change })),
    choice: isOther ? other : row && !taken(row) ? row.choice : null,
  };
}

/** How many rows stand below the part of the list that shows. */
function useRowsBelow(list: RefObject<HTMLDivElement | null>, pick: HostPick) {
  const [count, setCount] = useState(0);
  const look = useCallback(() => {
    const box = list.current;
    if (!box || box.scrollHeight <= box.clientHeight) return setCount(0);
    const end = box.scrollTop + box.clientHeight;
    const rows = [...box.querySelectorAll<HTMLElement>(".host-pick__row")];
    setCount(rows.filter((row) => row.offsetTop + row.offsetHeight > end + 1).length);
  }, [list]);
  useEffect(() => {
    look();
    window.addEventListener("resize", look);
    return () => window.removeEventListener("resize", look);
  }, [look, pick.shown.length, pick.isOther]);
  return { count, look };
}

interface HostListProps {
  pick: HostPick;
  sources: HostSources;
  taken?: (row: HostRow) => string | null;
  /** The computer that connects, or `null` for this one. */
  from: string | null;
  /** More ways to go on, beside **Another host…**. */
  actions?: ReactNode;
}

export function HostList({ pick, sources, taken = () => null, from, actions }: HostListProps) {
  const id = useId();
  const list = useRef<HTMLDivElement>(null);
  const below = useRowsBelow(list, pick);
  const { rows, filter, setFilter, shown, row: chosen, isOther, select } = pick;
  const note = sources.tailnet && TAILSCALE_NOTE[sources.tailnet.state];

  return (
    <div className="host-pick" data-other={isOther}>
      {rows.length > ROWS_WITH_NO_FILTER && (
        <input
          className="input"
          type="search"
          aria-label="Filter the hosts"
          placeholder="Filter by name or address"
          spellCheck={false}
          value={filter}
          onChange={(event) => setFilter(event.target.value)}
        />
      )}
      {rows.length > 0 && (
        <div className="host-pick__frame">
          <div
            ref={list}
            className="host-pick__list"
            role="radiogroup"
            aria-label="Host"
            onScroll={below.look}
          >
            {GROUPS.map(([group, title]) => {
              const members = shown.filter((row) => row.group === group);
              if (members.length === 0) return null;
              return (
                <div key={group} role="group" aria-labelledby={`${id}-${group}`}>
                  <div className="host-pick__group" id={`${id}-${group}`}>
                    {title}
                  </div>
                  {members.map((row) => {
                    const why = taken(row);
                    return (
                      <label key={row.key} className="host-pick__row" data-taken={!!why}>
                        <input
                          type="radio"
                          name={`${id}-host`}
                          checked={row.key === chosen?.key}
                          disabled={!!why}
                          onChange={() => select(row.key)}
                        />
                        <span className="host-pick__name">{row.name}</span>
                        <span className="host-pick__where">
                          <span className="host-pick__address" data-text={row.isText}>
                            {row.address}
                          </span>
                          {(why || row.offline) && (
                            <span className="host-pick__state">{why ?? "Offline"}</span>
                          )}
                        </span>
                      </label>
                    );
                  })}
                </div>
              );
            })}
            {shown.length === 0 && <p className="env-note">No host matches this text.</p>}
          </div>
          {below.count > 0 && (
            <p className="host-pick__more" aria-hidden="true">
              {below.count === 1 ? "1 more host below" : `${below.count} more hosts below`}
            </p>
          )}
        </div>
      )}
      {note && <p className="env-note">{note}</p>}
      {isOther && (
        <div className="host-pick__other">
          <div className="docker-field">
            <label className="t-label" htmlFor={`${id}-other`}>
              Address of the host
            </label>
            <input
              id={`${id}-other`}
              className="input input--mono"
              autoFocus
              value={pick.text}
              placeholder="user@host:port"
              spellCheck={false}
              autoComplete="off"
              aria-describedby={`${id}-other-note`}
              onChange={(event) => pick.setText(event.target.value)}
            />
            <p className="env-note" id={`${id}-other-note`}>
              Leave out the user and the port to use your user name of {from ?? "this computer"} and
              port 22.
            </p>
          </div>
          <details className="set-more host-pick__options">
            <summary>Options</summary>
            <div className="set-more__text">
              <SshSignInFields value={pick.fields} onChange={pick.change} from={from} />
              <SshWayFields
                value={pick.fields}
                onChange={pick.change}
                from={from}
                jumpHosts={sources.saved}
              />
            </div>
          </details>
        </div>
      )}
      <div className="env-actions">
        {!isOther && (
          <button type="button" className="btn btn--ghost btn--sm" onClick={() => select(null)}>
            Another host…
          </button>
        )}
        {actions}
      </div>
    </div>
  );
}
