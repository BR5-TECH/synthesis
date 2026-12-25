/**
 * The machines that the providers offer for a need
 * (`../../../specifications/ui/MPU-move-project-ui.md` MPU-FR-HJOP,
 * MPU-FR-IRNU, MPU-FR-LMYG, MPU-FR-LUIU).
 */
import { useId, useState } from "react";

import type { HostNeed, HostOffer } from "../../types";
import { ComputeFix } from "../compute/ComputeFix";
import { EXTRA_COST } from "../compute/computeText";
import { fixFor } from "../compute/providerFix";
import { Choice, CpuChoice } from "./NeedPicker";
import {
  ARCHITECTURES,
  AREAS,
  hourText,
  kindText,
  lifeText,
  machineText,
  missText,
  monthText,
  needText,
} from "./needModel";
import type { ChosenOffer, NeedState } from "./useNeed";

interface OfferRowProps {
  group: string;
  /** The name of the provider, where the rows are of more than one. */
  name?: string;
  offer: HostOffer;
  /** The second line. */
  text: string;
  /** What stands below the price for each hour. */
  month?: string;
  checked: boolean;
  onChoose: () => void;
}

export function OfferRow({ group, name, offer, text, month, checked, onChoose }: OfferRowProps) {
  return (
    <label className="offer" data-named={name !== undefined}>
      <input type="radio" name={group} checked={checked} onChange={onChoose} />
      {name !== undefined && <span className="offer__name">{name}</span>}
      <span className="offer__what">
        <span>{machineText(offer)}</span>
        <span className="offer__more">{text}</span>
      </span>
      <span className="offer__price">
        <span className="offer__hour">{hourText(offer)}</span>
        <span className="offer__more">{month ?? monthText(offer)}</span>
      </span>
    </label>
  );
}

/** The cheapest match of each provider, and why one has none. */
export function OfferList({ state }: { state: NeedState }) {
  const id = useId();
  const { answers, reading, error, selected, chosen } = state;
  if (answers === null || answers.length === 0) {
    return (
      <p className={error ? "env-note env-note--error" : "env-note"} role={error ? "alert" : "status"}>
        {error || (answers === null ? "Reading the machines and their prices…" : "")}
      </p>
    );
  }
  return (
    <div className="offers" aria-busy={reading}>
      <span className="offers__title" id={`${id}-title`}>
        Cheapest match of each provider
      </span>
      <div className="offers__list" role="radiogroup" aria-labelledby={`${id}-title`}>
        {answers.map((one) => {
          const offer = state.offerOf(one);
          if (offer)
            return (
              <OfferRow
                key={one.providerId}
                group={id}
                name={one.label}
                offer={offer}
                text={lifeText(offer)}
                checked={one.providerId === selected}
                onChoose={() => state.select(one.providerId)}
              />
            );
          const { nearest, failure } = one;
          return (
            <div key={one.providerId} className="offer offer--none">
              <span className="offer__name">{one.label}</span>
              <span className="offer__what">
                <span className="offer__more">{failure ? failure.message : missText(one)}</span>
                {nearest && (
                  <span className="offer__more">
                    Nearest: {machineText(nearest)}, {hourText(nearest)}
                  </span>
                )}
              </span>
              {nearest && (
                <button
                  type="button"
                  className="btn btn--default btn--sm"
                  aria-label={`Use the nearest machine of ${one.label}`}
                  onClick={() => state.pick(one.providerId, nearest)}
                >
                  Use this
                </button>
              )}
              {failure &&
                (fixFor(failure.code) ? (
                  <ComputeFix
                    providerId={one.providerId}
                    label={one.label}
                    code={failure.code}
                    onFixed={state.again}
                  />
                ) : (
                  <button type="button" className="btn btn--default btn--sm" onClick={state.again}>
                    Try again
                  </button>
                ))}
            </div>
          );
        })}
      </div>
      {error && (
        <p className="env-note env-note--error" role="alert">
          {error}
        </p>
      )}
      {chosen?.offer.extraCost && <p className="env-note">{EXTRA_COST}</p>}
    </div>
  );
}

interface AllMatchesProps {
  state: NeedState;
  need: HostNeed;
  onBack: () => void;
  onUse: () => void;
}

export const matchesTitle = (need: HostNeed) => `Machines with at least ${needText(need)}`;

const sameOffer = (a: ChosenOffer | null, providerId: string, offer: HostOffer) =>
  a?.providerId === providerId && a.offer.terms === offer.terms;

/** More rows than this of one provider say little more. */
const MOST_ROWS = 30;

export function AllMatches({ state, need, onBack, onUse }: AllMatchesProps) {
  const id = useId();
  const [marked, setMarked] = useState<ChosenOffer | null>(state.chosen);
  const answers = state.answers ?? [];
  // A filter can take the marked machine away.
  const isThere = answers.some(({ providerId, offers }) =>
    offers.some((offer) => sameOffer(marked, providerId, offer)),
  );
  return (
    <>
      <div className="modal__body env-dialog__scroll move-body">
        <div className="need__choices">
          <Choice
            label="Location"
            value={need.area}
            options={AREAS}
            onChange={(area) => state.change({ area })}
          />
          <Choice
            label="Processor"
            value={need.architecture ?? ""}
            options={ARCHITECTURES}
            onChange={(architecture) => state.change({ architecture: architecture || undefined })}
          />
          <CpuChoice need={need} onChange={state.change} />
        </div>
        {answers.map(({ providerId, label, offers }) => (
          <div key={providerId} className="offers">
            <span className="offers__title" id={`${id}-${providerId}`}>
              {label}
              {offers[0] && (offers[0].stopsWhenIdle ? ", stops when idle" : ", stays on")}
            </span>
            {offers.length === 0 ? (
              <p className="env-note">No machine matches.</p>
            ) : (
              <div
                className="offers__list"
                role="radiogroup"
                aria-labelledby={`${id}-${providerId}`}
              >
                {offers.slice(0, MOST_ROWS).map((offer) => (
                  <OfferRow
                    key={offer.terms}
                    group={id}
                    offer={offer}
                    text={kindText(offer)}
                    checked={sameOffer(marked, providerId, offer)}
                    onChoose={() => setMarked({ providerId, label, offer })}
                  />
                ))}
              </div>
            )}
            {offers.length > MOST_ROWS && (
              <p className="env-note">
                {offers.length - MOST_ROWS} more machines cost more than these.
              </p>
            )}
          </div>
        ))}
        <p className="env-note">
          Prices are from the providers, without traffic and taxes. You can change the size later.
        </p>
      </div>
      <div className="modal__actions">
        <button type="button" className="btn btn--ghost btn--sm" onClick={onBack}>
          Back
        </button>
        <button
          type="button"
          className="btn btn--primary btn--sm"
          disabled={!marked || !isThere}
          onClick={() => {
            if (!marked) return;
            state.pick(marked.providerId, marked.offer);
            onUse();
          }}
        >
          Use this machine
        </button>
      </div>
    </>
  );
}
