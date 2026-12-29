// Team › Members: every user (and any principal seen only in role bindings),
// their built-in roles, status and last activity, with the row actions an
// administrator needs. Disable and delete are refused by the server for
// yourself and for the last platform admin; the UI says so up front.
import { Ban, CircleCheck, Fingerprint, Pencil, Plus, ShieldCheck, Trash2, UserPlus, X } from "lucide-react";
import { useMemo, useState } from "react";

import { useBindings, useMe, useRevokeBinding, useUsers } from "../../api/hooks";
import type { RoleBinding, User } from "../../api/types";
import { type SignIn, loginOf, signInOf, useClearPasskeys, useDeleteUser, useUpdateUser } from "../../api/users";
import { errorText, useToast } from "../../app/toast";
import { DataTable, type Column } from "../ui/datatable";
import { FEmpty, Pill, StatusBadge } from "../ui/forge";
import { Confirm, RowMenu, type RowAction, ago, short, time } from "../ui";
import { roleLabel, useScopes } from "./roles";
import { EditUserDrawer } from "./UserDrawers";
import { shortId } from "../../lib/shortId";

interface Person {
  id: string;
  user: User | null;
  login: string;
  name: string;
  /** How they sign in; null when the account is not in the user list. */
  signIn: SignIn | null;
  bindings: RoleBinding[];
}

const SIGN_IN: Record<SignIn, { label: string; tone: "acc" | "line"; title: string }> = {
  sso: { label: "SSO", tone: "acc", title: "Signs in with single sign-on" },
  password: { label: "Password", tone: "line", title: "Signs in with a password (and passkeys or an authenticator app)" },
  token: { label: "API token", tone: "line", title: "Service account: no interactive sign-in, only API tokens. Manage it under Service accounts." },
};

type Pending =
  | { kind: "edit"; user: User }
  | { kind: "disable"; user: User }
  | { kind: "delete"; user: User }
  | { kind: "passkeys"; id: string; login: string }
  | { kind: "revoke"; binding: RoleBinding; login: string };

const initials = (s: string) => {
  const w = s.trim().split(/[\s._@-]+/).filter(Boolean);
  return ((w[0]?.[0] ?? "") + (w.length > 1 ? (w[1]?.[0] ?? "") : (w[0]?.[1] ?? ""))).toUpperCase() || "?";
};

/**
 * The Members table. `onGrant` opens the grant drawer for a login; `onAdd` the
 * add-user drawer (absent: may not create users). `canManage` is the caller's
 * users_manage: without it the user list is not requested and the account
 * actions (edit, passkeys, enable/disable, delete) are hidden.
 */
export function MembersTab({ canManage, onGrant, onAdd, onAccess }: { canManage: boolean; onGrant: (login?: string) => void; onAdd?: () => void; onAccess: (userId: string) => void }) {
  const users = useUsers(canManage);
  const bindings = useBindings();
  const me = useMe();
  const scopes = useScopes();
  const toast = useToast();
  const update = useUpdateUser();
  const del = useDeleteUser();
  const clearKeys = useClearPasskeys();
  const [pending, setPending] = useState<Pending | null>(null);
  const close = () => setPending(null);
  const myId = me.data?.user.id;

  const scopeLabel = (b: RoleBinding) =>
    b.scope.kind === "platform" ? "Platform" : (scopes.find((s) => s.value === `${b.scope.kind}:${b.scope.id}`)?.label ?? `${b.scope.kind} · ${short(b.scope.id)}`);

  const people = useMemo<Person[]>(() => {
    const byUser = new Map<string, RoleBinding[]>();
    for (const b of bindings.data ?? []) byUser.set(b.user_id, [...(byUser.get(b.user_id) ?? []), b]);
    const list: Person[] = (users.data ?? []).map((u) => ({ id: u.id, user: u, login: loginOf(u), name: u.display_name, signIn: signInOf(u), bindings: byUser.get(u.id) ?? [] }));
    for (const [id, bs] of byUser) if (!list.some((p) => p.id === id)) list.push({ id, user: null, login: shortId(id), name: "", signIn: null, bindings: bs });
    return list;
  }, [users.data, bindings.data]);

  const admins = people.filter((p) => p.bindings.some((b) => b.role === "platform_admin") && !p.user?.disabled).length;
  const guard = (p: Person): string | undefined =>
    p.id === myId ? "You cannot do this to your own account" : p.bindings.some((b) => b.role === "platform_admin") && admins <= 1 ? "The last platform admin cannot be disabled or deleted" : undefined;

  const actionsOf = (p: Person): RowAction[] => {
    const u = p.user;
    const why = guard(p);
    return [
      { label: "Grant role", icon: Plus, onSelect: () => onGrant(p.login) },
      { label: "Show access", icon: ShieldCheck, hidden: !u, onSelect: () => onAccess(p.id) },
      { label: "Edit name", icon: Pencil, hidden: !u || !canManage, onSelect: () => u && setPending({ kind: "edit", user: u }) },
      ...p.bindings.map((b) => ({ label: `Revoke ${roleLabel(b.role)} · ${scopeLabel(b)}`, icon: X, danger: true, onSelect: () => setPending({ kind: "revoke", binding: b, login: p.login }) })),
      { label: "Remove passkeys", icon: Fingerprint, danger: true, hidden: !u || !canManage || p.signIn === "token", onSelect: () => setPending({ kind: "passkeys", id: p.id, login: p.login }) },
      u?.disabled
        ? { label: "Enable", icon: CircleCheck, hidden: !canManage, onSelect: () => update.mutate({ id: u.id, disabled: false }, { onSuccess: () => toast(`${p.login} enabled`), onError: (e) => toast(errorText(e), "error") }) }
        : { label: "Disable", icon: Ban, danger: true, hidden: !u || !canManage, disabled: !!why, hint: why, onSelect: () => u && setPending({ kind: "disable", user: u }) },
      { label: "Delete", icon: Trash2, danger: true, hidden: !u || !canManage, disabled: !!why, hint: why, onSelect: () => u && setPending({ kind: "delete", user: u }) },
    ];
  };

  const columns: Column<Person>[] = [
    {
      id: "name",
      header: "Name",
      sort: (p) => (p.name || p.login).toLowerCase(),
      cell: (p) => (
        <div className="row">
          <div className="avatar">{initials(p.name || p.login)}</div>
          <div style={{ minWidth: 0 }}>
            <b className="trunc" title={p.name || p.login}>
              {p.name || p.login}
            </b>
            <div className="xs faint mono trunc" title={p.login} style={{ userSelect: "all" }}>
              {p.user ? (p.signIn === "token" ? `${p.login} · service account` : p.login) : `${p.login} · not in the user list`}
            </div>
          </div>
        </div>
      ),
    },
    {
      id: "signin",
      header: "Sign-in",
      sort: (p) => p.signIn ?? "",
      cell: (p) => {
        const s = p.signIn ? SIGN_IN[p.signIn] : null;
        return s ? (
          <Pill tone={s.tone} title={s.title}>
            {s.label}
          </Pill>
        ) : (
          <span className="faint">—</span>
        );
      },
    },
    {
      id: "roles",
      header: "Roles",
      sort: (p) => p.bindings.length,
      cell: (p) =>
        p.bindings.length ? (
          <div className="row wrap" style={{ gap: 4 }}>
            {p.bindings.map((b) => (
              <Pill key={b.id} tone={b.role === "platform_admin" ? "warn" : "acc"} title={`Granted ${ago(b.created_at)} · ${scopeLabel(b)}`}>
                {roleLabel(b.role)} <span className="faint">· {scopeLabel(b)}</span>
              </Pill>
            ))}
          </div>
        ) : (
          <span className="xs faint" title="Can sign in but sees nothing, unless a group or an Access role grants more">
            no built-in role
          </span>
        ),
    },
    {
      id: "status",
      header: "Status",
      sort: (p) => (p.user?.disabled ? 1 : 0),
      cell: (p) => (p.user ? <StatusBadge status={p.user.disabled ? "disabled" : "active"} tone={p.user.disabled ? "bad" : "ok"} /> : <span className="faint">—</span>),
    },
    {
      id: "last",
      header: "Last active",
      sort: (p) => -(p.user?.last_active ?? 0),
      cell: (p) =>
        p.user?.last_active ? (
          <span className="sm muted" title={time(p.user.last_active)}>
            {ago(p.user.last_active)}
          </span>
        ) : (
          <span className="faint">—</span>
        ),
    },
    {
      id: "created",
      header: "Created",
      hidden: true,
      sort: (p) => -(p.user?.created_at ?? 0),
      cell: (p) =>
        p.user?.created_at ? (
          <span className="sm muted" title={time(p.user.created_at)}>
            {ago(p.user.created_at)}
          </span>
        ) : (
          <span className="faint">—</span>
        ),
    },
    { id: "act", header: "", label: "Actions", right: true, width: "48px", cell: (p) => <RowMenu actions={actionsOf(p)} label={`Actions for ${p.login}`} /> },
  ];

  const roleNames = (p: Person) => (p.bindings.length ? p.bindings.map((b) => roleLabel(b.role)).join(", ") : "No role");

  return (
    <>
      <DataTable
        rows={(canManage && users.isPending) || bindings.isPending ? undefined : people}
        rowKey={(p) => p.id}
        columns={columns}
        loading={(canManage && users.isPending) || bindings.isPending}
        error={users.error ?? bindings.error}
        noun="members"
        storageKey="team-members"
        sort="name"
        placeholder="Search name, username or email"
        text={(p) => `${p.name} ${p.login} ${p.user?.email ?? ""} ${roleNames(p)}`}
        quick={{ get: (p) => (p.user ? (p.user.disabled ? "disabled" : "active") : "unknown"), tone: (v) => (v === "active" ? "ok" : v === "disabled" ? "bad" : "") }}
        facets={[
          { label: "Sign-in", get: (p) => (p.signIn ? SIGN_IN[p.signIn].label : "Unknown") },
          { label: "Role", get: (p) => (p.bindings.length ? roleLabel(p.bindings[0]?.role ?? "") : "No role") },
        ]}
        onRow={(p) => p.user && onAccess(p.id)}
        actions={
          onAdd ? (
            <button type="button" className="btn sm pri" onClick={onAdd} title="Add user">
              <UserPlus className="i" />
              <span>User</span>
            </button>
          ) : undefined
        }
        empty={<FEmpty icon={<UserPlus className="i" />} title="No members yet" action={onAdd && <button type="button" className="btn pri" onClick={onAdd}>Add user</button>}>Create an account, then grant it a role.</FEmpty>}
      />

      {pending?.kind === "edit" && <EditUserDrawer user={pending.user} onClose={close} />}
      {pending?.kind === "disable" && (
        <Confirm
          open
          onOpenChange={(o) => !o && !update.isPending && close()}
          title={`Disable ${loginOf(pending.user)}?`}
          body="They are signed out everywhere right away, and their API keys stop working. Their roles, groups and audit history stay; enable the account to restore access."
          confirmLabel="Disable"
          busy={update.isPending}
          onConfirm={() =>
            update.mutate(
              { id: pending.user.id, disabled: true },
              {
                onSuccess: () => {
                  toast(`${loginOf(pending.user)} disabled`);
                  close();
                },
                onError: (e) => toast(errorText(e), "error"),
              },
            )
          }
        />
      )}
      {pending?.kind === "delete" && (
        <Confirm
          open
          onOpenChange={(o) => !o && !del.isPending && close()}
          title={`Delete ${loginOf(pending.user)}?`}
          body="The account, its role bindings, group memberships, passkeys and API keys are removed. The audit log keeps their past actions. This needs an MFA check and cannot be undone; disable the account instead to keep it."
          confirmLabel="Delete"
          busy={del.isPending}
          onConfirm={() =>
            del.mutate(pending.user.id, {
              onSuccess: () => {
                toast(`${loginOf(pending.user)} deleted`);
                close();
              },
              onError: (e) => toast(errorText(e), "error"),
            })
          }
        />
      )}
      {pending?.kind === "passkeys" && (
        <Confirm
          open
          onOpenChange={(o) => !o && !clearKeys.isPending && close()}
          title="Remove all passkeys?"
          body={`Every passkey of ${pending.login} stops working immediately. They sign in with their password and authenticator app, and can add new passkeys afterwards. Use this when a device is lost or replaced.`}
          confirmLabel="Remove passkeys"
          busy={clearKeys.isPending}
          onConfirm={() =>
            clearKeys.mutate(pending.id, {
              onSuccess: (r) => {
                const n = typeof r?.removed === "number" ? r.removed : undefined;
                toast(n === 0 ? `${pending.login} had no passkeys` : `Removed ${n ?? "the"} passkey${n === 1 ? "" : "s"} of ${pending.login}`);
                close();
              },
              onError: (e) => toast(errorText(e), "error"),
            })
          }
        />
      )}
      {pending?.kind === "revoke" && <RevokeConfirm binding={pending.binding} login={pending.login} scope={scopeLabel(pending.binding)} onClose={close} />}
    </>
  );
}

function RevokeConfirm({ binding, login, scope, onClose }: { binding: RoleBinding; login: string; scope: string; onClose: () => void }) {
  const revoke = useRevokeBinding();
  const toast = useToast();
  return (
    <Confirm
      open
      onOpenChange={(o) => !o && !revoke.isPending && onClose()}
      title="Revoke role?"
      body={`${login} loses ${roleLabel(binding.role)} on ${scope} immediately, unless a group or an Access role still grants the same.`}
      confirmLabel="Revoke"
      busy={revoke.isPending}
      onConfirm={() =>
        revoke.mutate(binding.id, {
          onSuccess: () => {
            toast("Role revoked");
            onClose();
          },
          onError: (e) => toast(errorText(e), "error"),
        })
      }
    />
  );
}
