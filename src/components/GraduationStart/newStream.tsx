/**
 * The fields of **After current work** and of **Factory work queue** inside the
 * start dialog
 * (`../../../specifications/ui/GSD-graduation-start-dialog.md` GSD-FR-QGTC,
 * GSD-FR-JCLL, GSD-FR-OCXC, GSD-FR-RRBM, GSD-FR-UQZH, GSD-FR-KLQD,
 * GSD-FR-YCOM, GSD-FR-WJHN).
 *
 * Both ask a name, whose placeholder is the draft's name and which an empty
 * field leaves to that name. After current work names the branch checked out in
 * the active worktree, read only, because the run starts from it and its pull
 * request targets it. Factory work queue states that the choice approves the
 * item for the factory.
 */

/** GSD-FR-YCOM: the id of the line that says the branches could not be read. */
export const BRANCHES_FAILED_ID = "graduation-new-stream-branches-failed";

export interface NameFieldProps {
  name: string;
  onName: (name: string) => void;
  /** GSD-FR-WJHN: the draft's name, which an empty field takes. */
  placeholder: string;
  nameError: string | null;
  disabled: boolean;
  nameRef: React.RefObject<HTMLInputElement | null>;
}

function NameField({ name, onName, placeholder, nameError, disabled, nameRef }: NameFieldProps) {
  return (
    <>
      <label className="picker-field">
        <span className="picker-field__label">Name</span>
        <input
          className="input"
          ref={nameRef}
          value={name}
          placeholder={placeholder}
          disabled={disabled}
          aria-invalid={nameError ? true : undefined}
          aria-describedby={nameError ? "graduation-new-stream-error" : undefined}
          onChange={(event) => onName(event.target.value)}
        />
      </label>
      {nameError && (
        <p
          className="stream-select__error"
          id="graduation-new-stream-error"
          role="alert"
          data-testid="graduation-new-stream-error"
        >
          {nameError}
        </p>
      )}
    </>
  );
}

export interface NewStreamFieldsProps extends NameFieldProps {
  /** The branch checked out in the active worktree, or null while none is known. */
  branch: string | null;
  /** GSD-FR-YCOM: the branches could not be read. */
  branchesFailed?: boolean;
}

/** **After current work**: a name, and the branch the run starts from. */
export function NewStreamFields({
  branch,
  branchesFailed = false,
  ...name
}: NewStreamFieldsProps) {
  return (
    <div data-testid="graduation-new-stream">
      <NameField {...name} />
      {branch && (
        <p className="t-ui-xs graduation-start__note" data-testid="graduation-new-stream-branch">
          The run starts from <strong>{branch}</strong>. The pull request will target{" "}
          <strong>{branch}</strong>.
        </p>
      )}
      {branchesFailed && (
        <p
          className="stream-select__error"
          id={BRANCHES_FAILED_ID}
          role="alert"
          data-testid="graduation-new-stream-branches-failed"
        >
          The branches could not be read.
        </p>
      )}
      {/* GSD-FR-OCXC: the run is queued, and starts when a slot is free. */}
      <p className="t-ui-xs graduation-start__note" data-testid="graduation-new-stream-queued">
        The run is queued and starts in queue order when a project slot is free.
      </p>
    </div>
  );
}

/** **Factory work queue**: a name, and what the choice does. */
export function FactoryFields(name: NameFieldProps) {
  return (
    <div data-testid="graduation-factory">
      <NameField {...name} />
      {/* GSD-FR-KLQD */}
      <p className="t-ui-xs graduation-start__note" data-testid="graduation-factory-note">
        This choice approves the item for the factory. It shows in the work queue.
      </p>
    </div>
  );
}
