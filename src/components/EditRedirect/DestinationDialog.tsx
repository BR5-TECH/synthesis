/**
 * The dialog for the accepted edits of an agent (`EDR-edit-redirect.md`
 * EDR-FR-VWSD to EDR-FR-TJPV): every place of `"get edit destinations"`, in groups,
 * with the tasks that fit first.
 */
import { useEffect, useRef, useState } from "react";

import * as api from "../../api";
import { isImeComposing } from "../../imeComposition";
import { logInfo, logWarn } from "../../logging";
import { chooseDestination } from "../../state/editDestinations";
import { settleDestinationRequest, type DestinationRequest } from "../../state/editRedirectRequests";
import { EDIT_DESTINATION_ERRORS, type DestinationOption, type EditDestination, type EditDestinationChoice, type EditDestinations } from "../../types";
import { refusalText } from "../WorkStreamSelector/refusals";
import { DialogFrame, StreamName } from "./DialogFrame";
import { defaultStreamName } from "./streamName";

/** EDR-FR-SHMJ: a group with more rows than this has a filter. */
const FILTER_ABOVE = 6;
const NEW = "new_stream";

/** One text for one place, for the selection. */
const keyOf = (d: EditDestination): string => {
  switch (d.kind) {
    case "active":
      return "active";
    case "worktree":
      return `worktree:${d.path}`;
    case "stream":
      return `stream:${d.streamId}`;
    case "task_start":
      return `task:${d.itemId}`;
  }
};

const GROUPS: readonly { title: string; holds: (o: DestinationOption) => boolean }[] = [
  { title: "Branch of a task", holds: (o) => o.isTask && o.destination.kind === "stream" },
  { title: "With a task, when it starts", holds: (o) => o.destination.kind === "task_start" },
  { title: "Stream", holds: (o) => !o.isTask && o.destination.kind === "stream" },
  { title: "Another worktree", holds: (o) => o.destination.kind === "worktree" },
];

function wordsOf(error: string): string {
  if (error.includes(EDIT_DESTINATION_ERRORS.missing) || error.includes(EDIT_DESTINATION_ERRORS.unknown)) {
    return "This place is not there any more. Choose another one.";
  }
  return refusalText(error);
}

/** What a row says under its name. */
function noteOf(option: DestinationOption): string | null {
  if (option.destination.kind === "task_start") return "It has no branch yet. The edit goes there first.";
  if (option.busy) return "An agent works on it.";
  if (option.isMain) return "A main branch. You confirm the write.";
  return null;
}

export function DestinationDialog({ request }: { request: DestinationRequest }) {
  const { proposalId, fileName, count, then, opener } = request;
  const [places, setPlaces] = useState<EditDestinations | null>(null);
  const [picked, setPicked] = useState<string | null>(null);
  const [name, setName] = useState(() => defaultStreamName(fileName));
  const [filters, setFilters] = useState<Readonly<Record<string, string>>>({});
  const [failed, setFailed] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const firstRef = useRef<HTMLInputElement>(null);
  const live = useRef(true);
  useEffect(() => {
    live.current = true;
    return () => void (live.current = false);
  }, []);

  const read = () =>
    api
      .getEditDestinations(proposalId)
      .then((answer) => {
        if (!live.current) return;
        setPlaces(answer);
        // EDR-FR-SHMJ: the current place, else the first task that fits. With other
        // places to see, nothing is selected, so no accept goes to a place that is out of view.
        const first = answer.selected ?? answer.options.find((o) => o.fits) ?? null;
        const none = answer.options.some((o) => o.destination.kind !== "active") ? null : NEW;
        setPicked((held) => {
          const stands = held === NEW || answer.options.some((o) => keyOf(o.destination) === held);
          return held !== null && stands ? held : first ? keyOf(first.destination) : none;
        });
      })
      .catch((e: unknown) => {
        logWarn(["frontend"], "edit redirect could not list the places", { error: String(e) });
        if (!live.current) return;
        setPicked((held) => held ?? NEW);
        setFailed(true);
        setError("The places could not be read. You can still make a new stream.");
      });
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useEffect(() => void read(), [proposalId]);
  // The rows come after the frame, and the focus goes to the selected one.
  const shown = places !== null || failed;
  useEffect(() => {
    if (shown) firstRef.current?.focus();
  }, [shown]);

  const options = places?.options ?? [];
  const active = options.find((o) => o.destination.kind === "active") ?? null;
  const branch = active?.branch ?? null;
  const chosen: EditDestinationChoice | null =
    picked === NEW
      ? name.trim() === ""
        ? null
        : { kind: NEW, name: name.trim() }
      : (options.find((o) => keyOf(o.destination) === picked)?.destination ?? null);

  const submit = async () => {
    if (chosen === null || busy) return;
    setBusy(true);
    setError(null);
    try {
      const option = await chooseDestination(proposalId, chosen);
      logInfo(["frontend"], "edit redirect choice made", { kind: chosen.kind });
      settleDestinationRequest(option);
    } catch (e) {
      logWarn(["frontend"], "edit redirect choice refused", { kind: chosen.kind, error: String(e) });
      if (!live.current) return;
      setBusy(false);
      setError(wordsOf(String(e)));
      void read();
    }
  };

  const groups = GROUPS.map((group) => ({ ...group, all: options.filter(group.holds) })).filter(({ all }) => all.length > 0);
  // The row that has the focus at first: the selected one, else the first one.
  const entry = picked ?? (groups[0] ? keyOf(groups[0].all[0].destination) : NEW);

  const row = (option: DestinationOption, label = option.name) => {
    const key = keyOf(option.destination);
    const note = noteOf(option);
    return (
      <label key={key} className="edit-place" data-picked={picked === key || undefined}>
        <input
          ref={entry === key ? firstRef : undefined}
          type="radio"
          name="edit-place"
          checked={picked === key}
          onChange={() => setPicked(key)}
        />
        <span className="edit-place__name">{label}</span>
        {option.fits && <em className="edit-place__fits">fits this edit</em>}
        {option.branch && option.destination.kind === "worktree" && <code className="edit-place__branch">{option.branch}</code>}
        {note && <small>{note}</small>}
      </label>
    );
  };

  return (
    <DialogFrame
      text={
        <>
          {count === 1 ? "1 edit" : `${count} edits`} in {fileName}.
          {branch && (
            <>
              {" "}
              You stay on <code className="edit-redirect__branch">{branch}</code>.
            </>
          )}
        </>
      }
      error={error}
      busy={busy}
      primary={then === "accept" ? "Accept there" : "Use it"}
      canContinue={!busy && chosen !== null}
      initialFocus={firstRef}
      opener={opener}
      onCancel={() => {
        logInfo(["frontend"], "edit redirect cancelled", {});
        settleDestinationRequest(null);
      }}
      onSubmit={() => void submit()}
      testId="edit-destination-dialog"
    >
      {!shown && <p className="edit-redirect__text">Reading the places…</p>}
      {shown && (
        <div className="edit-places">
          {groups.map(({ title, all }) => {
            const filter = (filters[title] ?? "").trim().toLowerCase();
            const rows = all.filter((o) => keyOf(o.destination) === picked || o.name.toLowerCase().includes(filter));
            return (
              <section key={title} aria-label={title}>
                <h3 className="edit-places__title">{title}</h3>
                {all.length > FILTER_ABOVE && (
                  <input
                    className="input edit-places__filter"
                    type="search"
                    aria-label={`Filter: ${title}`}
                    placeholder="Filter by name"
                    value={filters[title] ?? ""}
                    onChange={(e) => setFilters({ ...filters, [title]: e.target.value })}
                  />
                )}
                {rows.map((option) => row(option))}
              </section>
            );
          })}
          <section aria-label="Other">
            <h3 className="edit-places__title">Other</h3>
            <label className="edit-place" data-picked={picked === NEW || undefined}>
              <input
                ref={entry === NEW ? firstRef : undefined}
                type="radio"
                name="edit-place"
                checked={picked === NEW}
                onChange={() => setPicked(NEW)}
              />
              <span className="edit-place__name">New stream</span>
              {branch && <small>A new branch from {branch}.</small>}
            </label>
            {picked === NEW && (
              <StreamName
                value={name}
                invalid={error !== null}
                onChange={setName}
                onEnter={(e) => {
                  if (e.key === "Enter" && !isImeComposing(e)) void submit();
                }}
              />
            )}
            {active && row(active, `${branch ?? active.name}, the active branch`)}
          </section>
        </div>
      )}
    </DialogFrame>
  );
}
