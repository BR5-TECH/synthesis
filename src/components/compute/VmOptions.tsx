/**
 * What a VM of a provider is, and when it ends (RXU-FR-KOFD, RXU-FR-MKQW,
 * RXU-FR-CZUL). The edit form and the options of the add flow use it.
 */
import type { DestroyWhen, DiskRules, ServerType } from "../../types/compute";
import { DESTROY_WHEN } from "./computeText";
import { NumberField, SelectField, TextField, type KindFieldsProps } from "./formFields";
import { AWS_REGIONS, locationsOf } from "./places";
import { SizePicker } from "./SizePicker";
import type { ServerTypeList } from "./useServerTypes";

interface VmOptionsProps extends Pick<KindFieldsProps, "input" | "patch"> {
  list: ServerTypeList;
  rules: DiskRules | null;
}

export function VmOptions({ input, patch, list, rules }: VmOptionsProps) {
  const { aws } = input;
  return (
    <>
      <div className="compute-form__row">
        <LocationField input={input} patch={patch} types={list.types} />
        <TextField
          label="Image"
          value={input.image}
          note={aws && "ubuntu-24.04, or the id of an AMI."}
          onChange={(image) => patch({ image })}
        />
      </div>
      {aws && (
        <TextField
          label="Subnet"
          optional
          value={aws.subnetId}
          placeholder="subnet-0123456789abcdef0"
          note="Leave empty to use the default network of the region."
          onChange={(subnetId) => patch((prev) => ({ aws: prev.aws && { ...prev.aws, subnetId } }))}
        />
      )}
      <SizePicker
        size={{ serverType: input.serverType, disk: input.disk }}
        onChange={({ serverType, disk }) => patch({ serverType, disk })}
        location={input.location}
        list={list}
        rules={rules}
      />
      <SelectField
        label="Destroy the VM"
        value={input.destroyWhen}
        options={DESTROY_WHEN}
        note="The idle timeout and the maximum lifetime apply with each choice. A VM that has no turn ends after the idle timeout, also while a pull request waits."
        onChange={(destroyWhen) => patch({ destroyWhen: destroyWhen as DestroyWhen })}
      />
      <div className="compute-form__row">
        <NumberField
          label="Idle timeout (minutes)"
          value={input.idleTimeoutMinutes}
          max={1440}
          onChange={(idleTimeoutMinutes) => patch({ idleTimeoutMinutes })}
        />
        <NumberField
          label="Maximum lifetime (minutes)"
          value={input.maxLifetimeMinutes}
          max={1440}
          onChange={(maxLifetimeMinutes) => patch({ maxLifetimeMinutes })}
        />
        <NumberField
          label="Maximum VMs"
          value={input.maxMachines}
          max={20}
          onChange={(maxMachines) => patch({ maxMachines })}
        />
      </div>
    </>
  );
}

function LocationField({
  input,
  patch,
  types,
}: Pick<KindFieldsProps, "input" | "patch"> & { types: readonly ServerType[] }) {
  if (input.kind === "aws") {
    return (
      <TextField
        label="AWS region"
        value={input.location}
        suggestions={AWS_REGIONS}
        onChange={(location) => patch({ location })}
      />
    );
  }
  return (
    <SelectField
      label="Location"
      value={input.location}
      options={locationsOf(types, input.location)}
      onChange={(location) => patch({ location })}
    />
  );
}
