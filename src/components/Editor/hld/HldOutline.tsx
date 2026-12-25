/**
 * The HLD outline of an HLD file (`HLE-hld-editor.md` HLE-FR-WXMB through
 * HLE-FR-MJHZ, HLE-FR-ESMW, HLE-FR-UTAO, HLE-FR-MKCV, HLE-FR-NKEA,
 * HLE-FR-UDGS, HLE-FR-JWKE, HLE-FR-BNYR): the
 * capabilities and features of the file, or the HLD tree where the project has
 * several HLD files, with the state dots, the gap and hunk badges, the Gaps
 * filter, the specifications that are not in the HLD, and the Decompose and
 * Analyze gaps actions.
 */
import { useState, type ReactNode } from "react";

import type { HldFeature, HldFile, ShelfTarget } from "../../../types";
import { showFactoryDone, showFactoryRefusal } from "../../../state/factoryToasts";
import { Icon } from "../../icons";
import { ShelfDialog, shelfEntryOf, shelfWords, takeOffShelf } from "../../Factory/ItemDialogs";
import { OverflowMenu } from "../../OverflowMenu";
import { duplicatesOf, featureDot, fileName, gapBadges, isSpecified, outlineOf, unplannedCount } from "./hldModel";
import type { HldEditor } from "./useHldEditor";

/** HLE-FR-TQZX: a hidden ID shows in the outline alone, so the menu copies it. */
async function copyId(id: string): Promise<void> {
  try {
    await navigator.clipboard.writeText(id);
    showFactoryDone(`Copied ${id}`);
  } catch (error) {
    showFactoryRefusal("The ID was not copied", error);
  }
}

function FeatureRow({ hld, file, feature }: { hld: HldEditor; file: HldFile; feature: HldFeature }) {
  const here = file.path === hld.path;
  const dot = featureDot(hld.state.data, feature.id);
  const [shelving, setShelving] = useState(false);
  const target: ShelfTarget = { kind: "hld_feature", featureId: feature.id };
  const shelved = shelfEntryOf(hld.state.data?.shelf ?? [], target);
  const badges = shelved ? [] : gapBadges(hld.gaps.data, feature.id);
  const hunks = here ? (hld.hunks.get(feature.id) ?? []) : [];
  const others = duplicatesOf(hld.index, feature.id, file.path, feature.line);
  const selected = here && hld.selected === feature.id;
  return (
    <li className="hld-feature" data-selected={selected ? "true" : undefined}>
      <button
        type="button"
        className="hld-feature__main"
        aria-current={selected ? "true" : undefined}
        data-testid={`hld-feature-${feature.id}`}
        onClick={() => hld.activate(file.path, feature.id)}
      >
        <span className="hld-feature__id">{feature.id}</span>
        <span className="hld-feature__title">{feature.title}</span>
        {dot && (
          <span
            className={`dot ${dot === "live" ? "dot--live" : "dot--active"}`}
            role="img"
            aria-label={dot === "live" ? "in runs" : "planned"}
            data-dot={dot}
          />
        )}
        {/* HLE-FR-VWFZ: the shelf is a choice of the author, so it is no gap. */}
        {shelved && (
          <span className="badge" title={shelfWords(shelved) || undefined}>
            on the shelf
          </span>
        )}
        {badges.map((b) => (
          <span key={b} className="badge badge--warn">
            {b}
          </span>
        ))}
        {isSpecified(hld.gaps.data, feature.id) && (
          <span className="badge" title="No plan item cites this feature, and a specification states it">
            specified
          </span>
        )}
        {others.length > 0 && (
          <span className="badge badge--danger" title={`Also at ${others.join(", ")}`}>
            duplicate ID
          </span>
        )}
      </button>
      {hunks.length > 0 && (
        <button
          type="button"
          className="badge badge--accent hld-feature__hunks"
          title="Show the first hunk"
          onClick={() => hld.revealHunk(hunks[0])}
        >
          {hunks.length} {hunks.length === 1 ? "hunk" : "hunks"}
        </button>
      )}
      <OverflowMenu
        floating
        label={`Actions of ${feature.id}`}
        toggleClassName="hld-feature__menu"
        entries={[
          { label: `Plan this with @${hld.planner ?? "planner"}`, onSelect: () => hld.planFeature(file, feature.id) },
          { label: "Copy ID", onSelect: () => void copyId(feature.id) },
          shelved
            ? { label: "Take off the shelf", onSelect: () => void takeOffShelf(target) }
            : { label: "Put on the shelf…", onSelect: () => setShelving(true) },
        ]}
      />
      {shelving && <ShelfDialog target={target} name={`${feature.id} ${feature.title}`} onClose={() => setShelving(false)} />}
    </li>
  );
}

function FileFeatures({ hld, file }: { hld: HldEditor; file: HldFile }) {
  const capabilities = outlineOf(file, hld.gaps.data, hld.gapsOnly);
  if (capabilities.length === 0) {
    return <p className="hld-outline__empty">{hld.gapsOnly ? "No feature has a gap." : "No feature."}</p>;
  }
  return (
    <>
      {capabilities.map((cap, i) => (
        <section key={`${cap.name ?? ""}:${i}`} className="hld-outline__capability">
          {cap.name && <h4 className="hld-outline__cap-name">{cap.name}</h4>}
          <ul className="hld-outline__features">
            {cap.features.map((f) => (
              <FeatureRow key={`${f.id}:${f.line}`} hld={hld} file={file} feature={f} />
            ))}
          </ul>
        </section>
      ))}
    </>
  );
}

/** HLE-FR-UTAO: one node of the HLD tree. The node of the open file is expanded. */
function TreeNode({ hld, file }: { hld: HldEditor; file: HldFile }) {
  const [open, setOpen] = useState(file.path === hld.path);
  return (
    <li className="hld-tree__node">
      <button
        type="button"
        className="hld-tree__head"
        aria-expanded={open}
        onClick={() => setOpen((o) => !o)}
      >
        <span className="hld-tree__caret" aria-hidden="true">
          {open ? "▾" : "▸"}
        </span>
        <span className="hld-tree__name">{fileName(file.path)}</span>
        {file.component && <span className="hld-tree__component">{file.component}</span>}
        <span className="hld-tree__count">{file.features.length}</span>
      </button>
      {open && <FileFeatures hld={hld} file={file} />}
    </li>
  );
}

/** HLE-FR-JWKE: the specifications with no HLD line, in one closed group. */
function OffHldSpecifications({ hld }: { hld: HldEditor }) {
  const [open, setOpen] = useState(false);
  const paths = hld.gaps.data?.offHldSpecifications ?? [];
  if (paths.length === 0) return null;
  return (
    <section className="hld-outline__off-hld" data-testid="hld-off-hld">
      <button type="button" className="hld-tree__head" aria-expanded={open} onClick={() => setOpen((o) => !o)}>
        <span className="hld-tree__caret" aria-hidden="true">
          {open ? "▾" : "▸"}
        </span>
        <span className="hld-tree__name">Not in the HLD</span>
        <span className="hld-tree__count">{paths.length}</span>
      </button>
      {open && (
        <ul className="hld-outline__features" aria-label="Specifications that are not in the HLD">
          {paths.map((path) => (
            <li key={path} className="hld-feature">
              <button type="button" className="hld-feature__main" title={path} onClick={() => hld.openSpecification(path)}>
                <span className="hld-feature__title">{fileName(path)}</span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

/** HLE-FR-MJHZ: one action of the footer. A narrow outline cuts the label, so the tooltip holds it. */
function FootAction({ variant, icon, label, onClick }: { variant: string; icon: ReactNode; label: string; onClick: () => void }) {
  return (
    <button type="button" className={`btn btn--sm hld-outline__action ${variant}`} title={label} onClick={onClick}>
      {icon}
      <span className="hld-outline__action-label">{label}</span>
    </button>
  );
}

export function HldOutline({ hld }: { hld: HldEditor }) {
  const files = hld.index.files;
  const unplanned = unplannedCount(hld.gaps.data);
  const planner = hld.planner ?? "planner";
  return (
    <aside className="hld-outline" aria-label="HLD outline" data-testid="hld-outline">
      <div className="hld-outline__head">
        <span className="hld-outline__title">HLD outline</span>
        <button
          type="button"
          className="btn btn--ghost btn--sm"
          aria-pressed={hld.gapsOnly}
          onClick={() => hld.setGapsOnly(!hld.gapsOnly)}
        >
          Gaps
        </button>
      </div>
      <div className="hld-outline__body">
        {files.length > 1 ? (
          <ul className="hld-tree" aria-label="HLD files">
            {files.map((f) => (
              <TreeNode key={f.path} hld={hld} file={f} />
            ))}
          </ul>
        ) : (
          <FileFeatures hld={hld} file={hld.file} />
        )}
        <OffHldSpecifications hld={hld} />
      </div>
      <div className="hld-outline__foot">
        <p className="hld-outline__legend">
          <span className="dot dot--active" aria-hidden="true" /> planned
          <span className="dot hld-outline__legend-live" aria-hidden="true" /> in runs
          <span className="hld-outline__unplanned">
            {unplanned} {unplanned === 1 ? "feature is" : "features are"} not planned
          </span>
        </p>
        <div className="hld-outline__actions">
          <FootAction variant="btn--primary" icon={<Icon.Boxes size={12} />} label={`Decompose with @${planner}…`} onClick={hld.decompose} />
          <FootAction variant="btn--default" icon={<Icon.Search size={12} />} label={`Analyze gaps with @${planner}…`} onClick={hld.analyzeGaps} />
        </div>
      </div>
    </aside>
  );
}
