// Built-in roles of one account: the pills, the scope's name and the question
// before a role is taken away. Shared by Members and Service accounts.
import { useRevokeBinding } from "../../api/hooks";
import type { RoleBinding } from "../../api/types";
import { errorText, useToast } from "../../app/toast";
import { Confirm, ago, short } from "../ui";
import { Pill } from "../ui/forge";
import { roleLabel, useScopes } from "./roles";

/** Names the scope of a binding, such as `Platform` or `shop / production`. */
export function useScopeLabel() {
  const scopes = useScopes();
  return (b: Pick<RoleBinding, "scope">) =>
    b.scope.kind === "platform" ? "Platform" : (scopes.find((s) => s.value === `${b.scope.kind}:${b.scope.id}`)?.label ?? `${b.scope.kind} · ${short(b.scope.id)}`);
}

export function RolePills({ bindings, scopeLabel }: { bindings: RoleBinding[]; scopeLabel: (b: RoleBinding) => string }) {
  return (
    <div className="row wrap" style={{ gap: 4 }}>
      {bindings.map((b) => (
        <Pill key={b.id} tone={b.role === "platform_admin" ? "warn" : "acc"} title={`Granted ${ago(b.created_at)} · ${scopeLabel(b)}`}>
          {roleLabel(b.role)} <span className="faint">· {scopeLabel(b)}</span>
        </Pill>
      ))}
    </div>
  );
}

export function RevokeConfirm({ binding, login, scope, onClose }: { binding: RoleBinding; login: string; scope: string; onClose: () => void }) {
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
