/**
 * A new VM: the need, the machines, and the providers that are not there yet
 * (`../../../specifications/ui/MPU-move-project-ui.md` MPU-FR-PPCD …
 * MPU-FR-VIIO, `../../../specifications/ui/RNU-remote-environments-ui.md`
 * RNU-FR-QILF).
 */
import { useEffect, useState } from "react";

import { runProvidersOnLaptop } from "../../api/invoke";
import { NeedPicker } from "./NeedPicker";
import { OfferList } from "./Offers";
import { ProviderRows, useProviderKinds } from "./ProviderRows";
import { SOURCE_TEXT } from "./needModel";
import { useNeed, type ChosenOffer } from "./useNeed";

export function useNewVm(project: string | null) {
  // The VM belongs to this laptop, also in a window of an environment.
  // This effect stands before those that read the providers.
  useEffect(() => runProvidersOnLaptop(), []);
  const need = useNeed({ project });
  const kinds = useProviderKinds();
  const [adds, setAdds] = useState(false);
  return { need, kinds, adds, setAdds };
}

export type NewVmState = ReturnType<typeof useNewVm>;

/** `null` where no machine is chosen, or a new price is not read yet. */
export const chosenOf = ({ need }: NewVmState): ChosenOffer | null =>
  need.reading ? null : need.chosen;

export function NewVm({ vm, onAll }: { vm: NewVmState; onAll: () => void }) {
  const { need: state, kinds, adds, setAdds } = vm;
  const { need, source, answers } = state;
  const hasNone = kinds.kinds !== null && kinds.providers.length === 0;
  const matches = (answers ?? []).reduce((sum, one) => sum + one.offers.length, 0);
  const isAdding = hasNone || adds;
  const added = () => {
    setAdds(false);
    void kinds.read();
    state.again();
  };
  return (
    <>
      {need && (
        <NeedPicker
          need={need}
          note={source ? SOURCE_TEXT[source] : ""}
          onChange={state.change}
          onLikeThisComputer={state.likeThisComputer}
        />
      )}
      {!hasNone && <OfferList state={state} />}
      {isAdding && kinds.missing.length > 0 && (
        <ProviderRows kinds={kinds.missing} providers={kinds.providers} onAdded={added} />
      )}
      {kinds.error && (
        <p className="env-note env-note--error" role="alert">
          {kinds.error}
        </p>
      )}
      {!hasNone && (
        <div className="env-actions">
          {matches > 0 && (
            <button type="button" className="btn btn--ghost btn--sm" onClick={onAll}>
              All matches ({matches})
            </button>
          )}
          {kinds.missing.length > 0 && (
            <button
              type="button"
              className="btn btn--ghost btn--sm"
              aria-expanded={adds}
              onClick={() => setAdds(!adds)}
            >
              {adds ? "Hide the providers" : "Add a provider…"}
            </button>
          )}
        </div>
      )}
    </>
  );
}
