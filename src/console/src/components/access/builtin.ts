// Built-in roles (role bindings, `/api/v1/role-bindings`) as the Access
// dashboard shows them next to access-profile assignments: read-only here,
// granted and revoked from Team › Members. Pure, so it is unit-tested.

import type { RoleBinding } from "../../api/types";

/** A built-in role a user holds at a resource, and why. */
export interface BuiltinHeld {
  binding: RoleBinding;
  /** Bound at exactly this resource. */
  direct: boolean;
  /** Why it applies when not direct: "platform-wide", "from shop". */
  via: string;
}

const keyOf = (b: RoleBinding) => `${b.scope.kind}:${b.scope.id}`;

/** A user's bindings; tolerates malformed rows from an older server. */
export function bindingsOf(bindings: readonly RoleBinding[] | undefined, user: string): RoleBinding[] {
  return (Array.isArray(bindings) ? bindings : []).filter((b) => !!b && b.user_id === user && !!b.scope && typeof b.scope.kind === "string");
}

/**
 * Built-in roles `user` holds at `key`: bound there (direct), at one of its
 * `ancestors` (nearest first, the workspace last), or platform-wide. Bindings
 * on scopes outside the tree (a tenant) are not placed on rows.
 */
export function builtinAt(bindings: readonly RoleBinding[] | undefined, user: string, key: string, ancestors: readonly string[], label: (key: string) => string): BuiltinHeld[] {
  const mine = bindingsOf(bindings, user);
  const out: BuiltinHeld[] = mine.filter((b) => keyOf(b) === key).map((binding) => ({ binding, direct: true, via: "" }));
  for (const k of ancestors) for (const b of mine) if (keyOf(b) === k) out.push({ binding: b, direct: false, via: `from ${label(k)}` });
  for (const b of mine) if (b.scope.kind === "platform") out.push({ binding: b, direct: false, via: "platform-wide" });
  return out;
}
