/**
 * The fields of an AWS provider (RXU-FR-BNKL, RXU-FR-EWSH). The author signs in
 * first, because the accounts, the roles, and the instance types come from it.
 */
import { useRef, useState } from "react";

import * as api from "../../api";
import { logWarn } from "../../logging";
import type { AwsAccount, AwsSettings } from "../../types/compute";
import { computeErrorCode, computeErrorMessage } from "./computeText";
import { NumberField, SelectField, TextField, type KindFieldsProps } from "./formFields";
import { ServerTypeField } from "./ServerTypeField";
import { useAwsSignIn } from "./useAwsSignIn";

export function AwsFields({ input, patch, provider }: KindFieldsProps) {
  const aws = input.aws as AwsSettings;
  const { waiting, error, signIn, cancel } = useAwsSignIn();
  const [accounts, setAccounts] = useState<AwsAccount[]>([]);
  const [roles, setRoles] = useState<string[]>([]);
  const [refusal, setRefusal] = useState<string | null>(null);
  /** The account whose roles are read. The answer for an earlier one is not used. */
  const asked = useRef("");
  const signedIn = Boolean(input.signInId);
  const signInButton = useRef<HTMLButtonElement>(null);

  const change = (next: Partial<AwsSettings>) =>
    patch((prev) => ({ aws: { ...(prev.aws as AwsSettings), ...next } }));

  const chooseAccount = async (signInId: string, account: AwsAccount, keepRole: string) => {
    asked.current = account.id;
    patch({ signInId });
    change({ accountId: account.id, accountName: account.name, roleName: "" });
    setRoles([]);
    setRefusal(null);
    try {
      const listed = await api.listComputeRoles(signInId, account.id);
      if (asked.current !== account.id) return;
      setRoles(listed);
      const only = listed.length === 1 ? listed[0] : "";
      change({ roleName: listed.includes(keepRole) ? keepRole : only });
    } catch (reason) {
      logWarn(["frontend", "remote"], "roles not read", { code: computeErrorCode(reason) });
      if (asked.current === account.id) setRefusal(computeErrorMessage(reason));
    }
  };

  const start = async () => {
    const done = await signIn(aws.startUrl, aws.ssoRegion);
    if (!done) return;
    setAccounts(done.accounts);
    const account =
      done.accounts.find((entry) => entry.id === aws.accountId) ??
      (done.accounts.length === 1 ? done.accounts[0] : undefined);
    if (account) {
      await chooseAccount(done.signInId, account, aws.roleName);
    } else {
      patch({ signInId: done.signInId });
      change({ accountId: "", accountName: "", roleName: "" });
    }
  };

  return (
    <>
      <div className="compute-form__row">
        <TextField
          label="Start URL"
          value={aws.startUrl}
          placeholder="https://acme.awsapps.com/start"
          note="The address of your AWS access portal (IAM Identity Center)."
          onChange={(startUrl) => change({ startUrl })}
        />
        <TextField
          label="Identity Center region"
          value={aws.ssoRegion}
          onChange={(ssoRegion) => change({ ssoRegion })}
        />
      </div>
      <div className="compute-sign-in">
        <button
          ref={signInButton}
          type="button"
          className="btn btn--default"
          // Not `disabled`, so the button keeps the focus during the sign-in.
          aria-disabled={waiting || !aws.startUrl.trim()}
          onClick={() => {
            if (!waiting && aws.startUrl.trim()) void start();
          }}
        >
          {signedIn || provider ? "Sign in again" : "Sign in to AWS"}
        </button>
        {waiting && (
          <button
            type="button"
            className="btn btn--ghost"
            onClick={() => {
              // This button goes away with the wait.
              signInButton.current?.focus();
              cancel();
            }}
          >
            Cancel the sign-in
          </button>
        )}
        <span className="t-ui-xs" role="status">
          {waiting
            ? "Approve the sign-in in your browser."
            : signedIn
              ? accounts.length > 0
                ? aws.roleName
                  ? "Signed in."
                  : "Signed in. Choose the account and the role."
                : "Signed in, but this user has no AWS account."
              : ""}
        </span>
      </div>
      {(error ?? refusal) && (
        <p className="docker-alert" role="alert">
          {error ?? refusal}
        </p>
      )}
      {signedIn && accounts.length > 0 && (
        <div className="compute-form__row">
          <SelectField
            label="Account"
            value={aws.accountId}
            options={[
              ...(aws.accountId ? [] : ([["", "Choose an account"]] as const)),
              ...accounts.map((a) => [a.id, `${a.name} (${a.id})`] as const),
            ]}
            onChange={(id) => {
              const account = accounts.find((entry) => entry.id === id);
              if (account) void chooseAccount(input.signInId as string, account, aws.roleName);
            }}
          />
          <SelectField
            label="Role"
            value={aws.roleName}
            options={[
              ...(aws.roleName ? [] : ([["", "Choose a role"]] as const)),
              ...roles.map((role) => [role, role] as const),
            ]}
            onChange={(roleName) => change({ roleName })}
          />
        </div>
      )}
      {!signedIn && provider && (
        <p className="t-ui-xs">
          Account {aws.accountName} ({aws.accountId}), role {aws.roleName}. Sign in again to change
          them.
        </p>
      )}
      {(signedIn || provider) && (
        <>
          <div className="compute-form__row">
            <TextField
              label="AWS region"
              value={input.location}
              onChange={(location) => patch({ location })}
            />
            <TextField
              label="Image"
              value={input.image}
              note="ubuntu-24.04, or the id of an AMI."
              onChange={(image) => patch({ image })}
            />
          </div>
          <ServerTypeField
            input={input}
            saved={Boolean(provider)}
            onChange={(serverType) => patch({ serverType })}
          />
          <div className="compute-form__row">
            <NumberField
              label="Disk (GB)"
              min={20}
              max={1000}
              value={aws.diskGb}
              onChange={(diskGb) => change({ diskGb })}
            />
            <TextField
              label="Subnet"
              optional
              value={aws.subnetId}
              placeholder="subnet-0123456789abcdef0"
              note="Leave empty to use the default network of the region."
              onChange={(subnetId) => change({ subnetId })}
            />
          </div>
        </>
      )}
    </>
  );
}
