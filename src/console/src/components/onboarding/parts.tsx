// Pieces both ways of adding a node share: the step heading, the placement
// pickers and the terminal account the installer creates.

import { useAllEnvironments, useClusters } from "../../api/hooks";
import { Field, Input, Select, Switch } from "../ui";

/** The terminal account the installer creates (D-078). */
export interface TerminalAccount {
  create: boolean;
  name: string;
  sudo: boolean;
}
export const DEFAULT_ACCOUNT: TerminalAccount = {
  create: true,
  name: "forge-ops",
  sudo: false,
};
const ACCOUNT_NAME = /^[a-z_][a-z0-9_-]{0,31}$/;

/** Name of the account to create, or `undefined` when none is wanted. */
export const accountName = (a: TerminalAccount) =>
  a.create && a.name.trim() ? a.name.trim() : undefined;

export function TerminalAccountFields({
  value,
  onChange,
}: {
  value: TerminalAccount;
  onChange: (v: TerminalAccount) => void;
}) {
  const invalid = value.create && !ACCOUNT_NAME.test(value.name.trim());
  return (
    <div className="space-y-2">
      <Switch
        checked={value.create}
        onChange={(create) => onChange({ ...value, create })}
        label="Create a terminal account"
      />
      {value.create && (
        <div className="flex flex-wrap items-end gap-3 pl-9">
          <div className="w-56">
            <Field
              label="Account name"
              hint={
                invalid
                  ? "Use a-z, 0-9, _ and -, starting with a letter."
                  : undefined
              }
            >
              <Input
                value={value.name}
                maxLength={32}
                onChange={(e) => onChange({ ...value, name: e.target.value })}
                spellCheck={false}
                autoComplete="off"
              />
            </Field>
          </div>
          <div className="pb-2">
            <Switch
              checked={value.sudo}
              onChange={(sudo) => onChange({ ...value, sudo })}
              label="Allow sudo"
            />
          </div>
        </div>
      )}
      <p className="text-xs text-faint">
        No password: it signs in only through Forge's browser terminal, with
        short-lived certificates for this node. Sudo is passwordless and off
        unless you allow it.
      </p>
    </div>
  );
}

export function Placement({
  cluster,
  env,
  onCluster,
  onEnv,
}: {
  cluster: string;
  env: string;
  onCluster: (v: string) => void;
  onEnv: (v: string) => void;
}) {
  const clusters = useClusters().data ?? [];
  const envs = useAllEnvironments().data ?? [];
  return (
    <div className="grid gap-3 sm:grid-cols-2">
      <Field label="Cluster">
        <Select value={cluster} onChange={(e) => onCluster(e.target.value)}>
          <option value="">Unassigned</option>
          {clusters.map((c) => (
            <option key={c.id} value={c.id}>
              {c.name}
            </option>
          ))}
        </Select>
      </Field>
      <Field label="Environment">
        <Select value={env} onChange={(e) => onEnv(e.target.value)}>
          <option value="">None</option>
          {envs.map((e) => (
            <option key={e.id} value={e.id}>
              {e.name}
            </option>
          ))}
        </Select>
      </Field>
    </div>
  );
}

export function StepHeading({
  n,
  title,
  done,
}: {
  n: number;
  title: string;
  done?: boolean;
}) {
  return (
    <div className="mb-3 flex items-center gap-2">
      <span
        className={`grid size-6 place-items-center rounded-full text-xs font-semibold ${done ? "bg-ok text-bg" : "btn-primary text-white"}`}
      >
        {n}
      </span>
      <h3 className="font-semibold">{title}</h3>
    </div>
  );
}
