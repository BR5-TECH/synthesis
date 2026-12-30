/**
 * All features of the project in the side of the Dashboard
 * (`AFT-all-features.md`). It makes no call of its own.
 */
import { Mark } from "../line/LineTrack";
import { dueWords, type ProjectLineModel } from "../line/projectLineModel";
import { featureGroups, FILTERS, inFilter, shownGroups, type FeatureFilter, type FeatureRow, type ShownGroup } from "./featuresModel";
import { useKept } from "./useKept";

/** AFT-FR-KRGF. */
const CUT = 20;

function Rows({ rows, onOpen }: { rows: readonly FeatureRow[]; onOpen: (row: FeatureRow) => void }) {
  return (
    <ul>
      {rows.map((row) => {
        const { feature } = row;
        const tasks = feature.marks.length;
        return (
          <li key={feature.id}>
            <button type="button" className="dash-queue__row" onClick={() => onOpen(row)}>
              <Mark kind={feature.tone} />
              <span className="dash-queue__name">
                {feature.name}
                {feature.kind !== "hld_feature" && !feature.outside && (
                  <small>
                    {tasks} {tasks === 1 ? "task" : "tasks"} · {feature.merged} merged
                  </small>
                )}
              </span>
              <span className="dash-queue__next" data-tone={feature.tone}>
                {feature.words}
              </span>
            </button>
          </li>
        );
      })}
    </ul>
  );
}

function Group({
  group,
  open,
  onToggle,
  onOpen,
}: {
  group: ShownGroup;
  open: boolean;
  /** Absent while the search opens each group. */
  onToggle?: () => void;
  onOpen: (row: FeatureRow) => void;
}) {
  const [whole, setWhole] = useKept(`features:whole:${group.key}`, false);
  const [merged, setMerged] = useKept(`features:merged:${group.key}`, false);
  const fact = [`${group.merged} of ${group.total} merged`, group.due ? `due ${dueWords(group.due)}` : null]
    .filter(Boolean)
    .join(" · ");
  return (
    <section aria-label={group.name}>
      <button type="button" className="dash-queue__fold" aria-expanded={open} disabled={!onToggle} onClick={onToggle}>
        {group.name} <span>{fact}</span>
      </button>
      {open && (
        <>
          <Rows rows={group.shown.slice(0, whole ? undefined : CUT)} onOpen={onOpen} />
          {group.shown.length > CUT && (
            // The button stays, so the focus does not go with it.
            <button type="button" className="dash-queue__more" aria-expanded={whole} onClick={() => setWhole((held) => !held)}>
              {whole ? "Show fewer" : `${group.shown.length - CUT} more`}
            </button>
          )}
          {group.folded.length > 0 && (
            <>
              <button type="button" className="dash-queue__more" aria-expanded={merged} onClick={() => setMerged((held) => !held)}>
                Merged {group.folded.length}
              </button>
              {merged && <Rows rows={group.folded} onOpen={onOpen} />}
            </>
          )}
        </>
      )}
    </section>
  );
}

export function AllFeatures({ model, onOpen }: { model: ProjectLineModel; onOpen: (row: FeatureRow) => void }) {
  const [filter, setFilter] = useKept<FeatureFilter>("features:filter", "open");
  const [query, setQuery] = useKept("features:query", "");
  /** The groups that the author opened or closed. */
  const [toggled, setToggled] = useKept<ReadonlyMap<string, boolean>>("features:toggled", new Map());
  const groups = featureGroups(model);
  const rows = groups.flatMap((g) => g.rows);
  const shown = shownGroups(groups, filter, query);
  const searching = query.trim() !== "";
  return (
    <div className="dash-queue" data-testid="all-features">
      <input
        type="search"
        className="input dash-queue__find"
        aria-label="Find a feature"
        placeholder="Find a feature"
        value={query}
        onChange={(e) => setQuery(e.target.value)}
        onKeyDown={(e) => {
          // The first Escape empties the field. The next one closes the side.
          if (e.key !== "Escape" || query === "") return;
          e.preventDefault();
          e.stopPropagation();
          setQuery("");
        }}
      />
      <div className="dm-seg" role="radiogroup" aria-label="Which features">
        {FILTERS.map(({ value, label }) => (
          <button
            key={value}
            type="button"
            role="radio"
            className="dm-seg__btn"
            aria-checked={filter === value}
            onClick={() => setFilter(value)}
          >
            {label} {rows.filter((r) => inFilter(r.feature, value)).length}
          </button>
        ))}
      </div>
      {searching && shown.length === 0 && <p className="dash-queue__none">No feature has this name.</p>}
      {shown.map((group) => {
        const open = searching || (toggled.get(group.key) ?? group.current);
        return (
          <Group
            key={group.key}
            group={group}
            open={open}
            onToggle={searching ? undefined : () => setToggled((held) => new Map(held).set(group.key, !open))}
            onOpen={onOpen}
          />
        );
      })}
    </div>
  );
}
