// Team › Service accounts: the built-in roles of each account and the actions
// around them. The panel itself (accounts and tokens) is shared with the
// profile page, which shows no roles.
import { Ban, CircleCheck, Plus, ShieldCheck, X } from "lucide-react";
import { useState } from "react";

import { useAssignments, useGroups, useProfiles } from "../../api/accessControl";
import { useBindings } from "../../api/hooks";
import { type ServiceAccount, useSetServiceAccountDisabled } from "../../api/settings";
import type { RoleBinding } from "../../api/types";
import { errorText, useToast } from "../../app/toast";
import type { AccountAccess } from "../settings/SettingsSections";
import { Confirm } from "../ui";
import { Pill } from "../ui/forge";
import { RevokeConfirm, RolePills, useScopeLabel } from "./bindings";
import { roleLabel } from "./roles";

type Pending = { kind: "disable"; account: ServiceAccount } | { kind: "revoke"; account: ServiceAccount; binding: RoleBinding };

/** The roles column, row actions and dialogs for `ServiceAccountsPanel`. */
export function useAccountAccess({ onGrant, onAccess }: { onGrant: (login: string) => void; onAccess: (id: string) => void }): AccountAccess {
  const bindings = useBindings();
  const scopeLabel = useScopeLabel();
  const toast = useToast();
  const set = useSetServiceAccountDisabled();
  const [pending, setPending] = useState<Pending | null>(null);
  const close = () => setPending(null);
  const assignments = useAssignments().data ?? [];
  const profiles = useProfiles().data ?? [];
  const groups = useGroups().data ?? [];
  /** The Access roles an account has itself or through a group. */
  const given = (a: ServiceAccount) =>
    assignments.flatMap((x) => {
      const group = groups.find((g) => g.id === x.group_id && g.members.includes(a.id));
      if (x.user_id !== a.id && !group) return [];
      const on = scopeLabel(x);
      return [{ id: x.id, name: profiles.find((p) => p.id === x.profile_id)?.name ?? "Access role", on, title: `Access role on ${on}${group ? `, through the group ${group.name}` : ""}` }];
    });
  const of = (a: ServiceAccount) => (bindings.data ?? []).filter((b) => b.user_id === a.id);

  const change = (a: ServiceAccount, disabled: boolean) =>
    set.mutate(
      { id: a.id, disabled },
      {
        onSuccess: () => {
          toast(`${a.name} ${disabled ? "disabled" : "enabled"}`);
          close();
        },
        onError: (e) => toast(errorText(e), "error"),
      },
    );

  return {
    roles: (a) => {
      const mine = of(a);
      const more = given(a);
      if (mine.length || more.length)
        return (
          <div className="row wrap" style={{ gap: 4 }}>
            {mine.length > 0 && <RolePills bindings={mine} scopeLabel={scopeLabel} />}
            {more.map((r) => (
              <Pill key={r.id} title={r.title}>
                {r.name} <span className="faint">· {r.on}</span>
              </Pill>
            ))}
          </div>
        );
      return (
        <span className="xs faint" title={bindings.data ? "Reaches nothing" : undefined}>
          {bindings.data ? "no role" : "—"}
        </span>
      );
    },
    actions: (a) => [
      { label: "Grant role", icon: Plus, onSelect: () => onGrant(a.name) },
      { label: "Show access", icon: ShieldCheck, onSelect: () => onAccess(a.id) },
      ...of(a).map((b) => ({ label: `Revoke ${roleLabel(b.role)} · ${scopeLabel(b)}`, icon: X, danger: true, onSelect: () => setPending({ kind: "revoke", account: a, binding: b }) })),
      a.disabled
        ? { label: "Enable", icon: CircleCheck, onSelect: () => change(a, false) }
        : { label: "Disable", icon: Ban, danger: true, onSelect: () => setPending({ kind: "disable", account: a }) },
    ],
    dialogs: (
      <>
        {pending?.kind === "disable" && (
          <Confirm
            open
            onOpenChange={(o) => !o && !set.isPending && close()}
            title={`Disable ${pending.account.name}?`}
            body="Its tokens are deleted and stop working right away. Its roles and audit history stay. After you enable it again, it needs new tokens."
            confirmLabel="Disable"
            busy={set.isPending}
            onConfirm={() => change(pending.account, true)}
          />
        )}
        {pending?.kind === "revoke" && <RevokeConfirm binding={pending.binding} login={pending.account.name} scope={scopeLabel(pending.binding)} onClose={close} />}
      </>
    ),
  };
}
