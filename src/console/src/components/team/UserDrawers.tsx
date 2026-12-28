// Team drawers: create a user (password sign-in), grant a built-in role, and
// rename a user. Each mounts when open, so its first state is the reset.
import { Loader2 } from "lucide-react";
import { useState } from "react";

import { ApiError } from "../../api/client";
import { useCreateUser, useGrant } from "../../api/hooks";
import type { Role, User } from "../../api/types";
import { loginOf, useUpdateUser } from "../../api/users";
import { errorText, useToast } from "../../app/toast";
import { Hint } from "../ui/forge";
import { Drawer, Select } from "../ui";
import { ROLES, roleLabel, useScopes } from "./roles";

const NAME_PATTERN = "[A-Za-z0-9][A-Za-z0-9._\\-]{2,63}";

/** Drawer footer: Cancel and the submit button of `form`. `note` says why it is disabled. */
export function Foot({ form, busy, label, onCancel, disabled, note }: { form: string; busy: boolean; label: string; onCancel: () => void; disabled?: boolean; note?: string | null }) {
  return (
    <>
      <span className="grow trunc xs muted" title={note ?? undefined}>
        {note}
      </span>
      <button type="button" className="btn" onClick={onCancel}>
        Cancel
      </button>
      <button type="submit" form={form} className="btn pri" disabled={busy || disabled}>
        {busy && <Loader2 className="i animate-spin" />}
        {label}
      </button>
    </>
  );
}

/** Creates a user with a password. Invitations by email are not built: share the password securely. */
export function AddUserDrawer({ onClose, onCreated }: { onClose: () => void; onCreated: (login: string) => void }) {
  const create = useCreateUser();
  const toast = useToast();
  const [u, setU] = useState({ username: "", email: "", display_name: "", password: "" });
  const denied = create.error instanceof ApiError && create.error.status === 403 && create.error.code !== "step_up_required";

  return (
    <Drawer open onOpenChange={(o) => !o && onClose()} title="Add user" sub="Team & access" footer={<Foot form="team-add-user" busy={create.isPending} label="Create user" onCancel={onClose} />}>
      <form
        id="team-add-user"
        onSubmit={(e) => {
          e.preventDefault();
          create.mutate(
            { username: u.username.trim() || undefined, email: u.email.trim() || undefined, display_name: u.display_name.trim(), password: u.password },
            {
              onSuccess: (x) => {
                toast(`User ${loginOf(x)} created`);
                onCreated(loginOf(x));
              },
              onError: (err) => toast(err instanceof ApiError && err.status === 403 && err.code !== "step_up_required" ? "Only platform admins create users." : errorText(err), "error"),
            },
          );
        }}
      >
        <div className="field">
          <label htmlFor="nu-username">Username</label>
          <input id="nu-username" className="input mono" autoCapitalize="none" spellCheck={false} pattern={NAME_PATTERN} required={!u.email} value={u.username} onChange={(e) => setU({ ...u, username: e.target.value })} />
          <span className="help">Letters, digits, ".", "_" or "-". Optional when an email is given.</span>
        </div>
        <div className="field">
          <label htmlFor="nu-email">Email</label>
          <input id="nu-email" className="input" type="email" required={!u.username} value={u.email} onChange={(e) => setU({ ...u, email: e.target.value })} />
          <span className="help">Optional when a username is given.</span>
        </div>
        <div className="field">
          <label htmlFor="nu-name">Name</label>
          <input id="nu-name" className="input" required maxLength={100} value={u.display_name} onChange={(e) => setU({ ...u, display_name: e.target.value })} />
        </div>
        <div className="field">
          <label htmlFor="nu-password">Initial password</label>
          <input id="nu-password" className="input" type="password" required minLength={12} autoComplete="new-password" value={u.password} onChange={(e) => setU({ ...u, password: e.target.value })} />
          <span className="help">At least 12 characters. Share it securely; the user can enrol MFA after signing in.</span>
        </div>
        <Hint>People using single sign-on get an account the first time they sign in with your identity provider; grant their roles afterwards.</Hint>
        {denied && (
          <div className="mt">
            <Hint tone="bad">
              Creating an account needs <span className="mono">user.manage</span> on the platform. Ask a platform admin.
            </Hint>
          </div>
        )}
      </form>
    </Drawer>
  );
}

/** Grants a built-in role on a scope. `login` preselects the member. */
export function GrantRoleDrawer({ login, logins, onClose }: { login?: string; logins: string[]; onClose: () => void }) {
  const grant = useGrant();
  const toast = useToast();
  const scopes = useScopes();
  // Never default to platform scope: an unloaded workspace must not widen a grant.
  const defaultScope = scopes.find((s) => s.value.startsWith("workspace:"))?.value ?? "";
  const [g, setG] = useState({ email: login ?? "", role: "operator" as Role, scope: "" });
  const scope = g.role === "platform_admin" ? "platform:root" : g.scope || defaultScope;

  return (
    <Drawer
      open
      onOpenChange={(o) => !o && onClose()}
      title="Grant role"
      sub="Applies immediately, including to running jobs"
      footer={<Foot form="team-grant" busy={grant.isPending} label="Grant" onCancel={onClose} disabled={!scope || !g.email.trim()} />}
    >
      <form
        id="team-grant"
        onSubmit={(e) => {
          e.preventDefault();
          grant.mutate(
            { email: g.email.trim(), role: g.role, scope },
            {
              onSuccess: () => {
                toast(`${roleLabel(g.role)} granted to ${g.email.trim()}`);
                onClose();
              },
              onError: (err) => toast(errorText(err), "error"),
            },
          );
        }}
      >
        <div className="field">
          <label htmlFor="gr-login">Username or email</label>
          <input id="gr-login" className="input mono" required autoCapitalize="none" spellCheck={false} list="team-logins" value={g.email} onChange={(e) => setG({ ...g, email: e.target.value })} />
          <datalist id="team-logins">
            {logins.map((l) => (
              <option key={l} value={l} />
            ))}
          </datalist>
        </div>
        <div className="field">
          <label>Role</label>
          <Select aria-label="Role" value={g.role} onChange={(e) => setG({ ...g, role: e.target.value as Role })}>
            {ROLES.map((r) => (
              <option key={r.id} value={r.id}>
                {r.label}
              </option>
            ))}
          </Select>
          <span className="help">{ROLES.find((r) => r.id === g.role)?.help}</span>
        </div>
        {g.role === "platform_admin" ? (
          <Hint tone="warn">Platform admin applies to every workspace and includes plugins. Grant it sparingly.</Hint>
        ) : (
          <div className="field">
            <label>Scope</label>
            <Select aria-label="Scope" value={scope} onChange={(e) => setG({ ...g, scope: e.target.value })}>
              {scopes.map((s) => (
                <option key={s.value} value={s.value}>
                  {s.label}
                </option>
              ))}
            </Select>
            <span className="help">The role applies there and on everything below it.</span>
          </div>
        )}
      </form>
    </Drawer>
  );
}

/** Renames a user (`PATCH /users/{id}`). */
export function EditUserDrawer({ user, onClose }: { user: User; onClose: () => void }) {
  const update = useUpdateUser();
  const toast = useToast();
  const [name, setName] = useState(user.display_name);

  return (
    <Drawer
      open
      onOpenChange={(o) => !o && onClose()}
      title={`Edit ${loginOf(user)}`}
      sub="Team & access"
      footer={<Foot form="team-edit-user" busy={update.isPending} label="Save" onCancel={onClose} disabled={!name.trim() || name.trim() === user.display_name} />}
    >
      <form
        id="team-edit-user"
        onSubmit={(e) => {
          e.preventDefault();
          update.mutate(
            { id: user.id, display_name: name.trim() },
            {
              onSuccess: () => {
                toast("User updated");
                onClose();
              },
              onError: (err) => toast(errorText(err), "error"),
            },
          );
        }}
      >
        <div className="field">
          <label htmlFor="eu-name">Name</label>
          <input id="eu-name" className="input" required maxLength={100} value={name} onChange={(e) => setName(e.target.value)} />
        </div>
        <div className="field">
          <label>Signs in as</label>
          <span className="mono" style={{ userSelect: "all" }}>
            {loginOf(user)}
          </span>
          <span className="help">Users change their own username and email on their profile.</span>
        </div>
      </form>
    </Drawer>
  );
}
