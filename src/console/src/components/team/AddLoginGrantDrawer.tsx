// Adds a login grant (D-333): who, where, which accounts, and the limits.
// Mounts when open, so its first state is the reset (or the finding it covers).
import { useState } from "react";

import { useGroups } from "../../api/accessControl";
import { useServerLogins, useUsers } from "../../api/hooks";
import { type Named, useCreateLoginGrant } from "../../api/loginGrants";
import { loginOf } from "../../api/users";
import { errorText, useToast } from "../../app/toast";
import { useForm } from "../../lib/useForm";
import { ScopeLabel, ScopePicker, useScopeIndex } from "../access/scopes";
import { ChipInput } from "../ChipInput";
import { Drawer, Select, Switch } from "../ui";
import { EXPIRIES, type Expiry, GRANT_SCOPES, type GrantForm, accountProblem, emptyGrantForm, formBody, formProblem, splitAccounts } from "./loginGrants";
import { Foot } from "./UserDrawers";

/** `initial` prefills the form; `person` names its user while the user list loads or when they are not in it. */
export function AddLoginGrantDrawer({ initial, person, onClose }: { initial?: GrantForm; person?: Named; onClose: () => void }) {
  const [form, set] = useForm<GrantForm>(() => initial ?? emptyGrantForm());
  const [now] = useState(() => Date.now());
  const create = useCreateLoginGrant();
  const toast = useToast();
  const idx = useScopeIndex();
  const users = useUsers();
  const groups = useGroups();

  const [kind = "", id = ""] = form.scope.split(":");
  const node = kind === "server" ? id : undefined;
  const logins = useServerLogins(node).data;
  const reported = [...new Set([...(logins?.saved ?? logins?.logins ?? []), ...(logins?.discovered ?? [])])];
  const problem = formProblem(form, now);

  const people = (users.data ?? []).filter((u) => !u.disabled);
  const extra = person && form.user === person.id && !people.some((u) => u.id === person.id) ? person : null;
  const defaults = form.anyAccount ? [...new Set([...form.accounts, ...reported])] : form.accounts;

  return (
    <Drawer
      open
      onOpenChange={(o) => !o && !create.isPending && onClose()}
      title="Add login grant"
      sub="Which accounts somebody may use on nodes"
      footer={<Foot form="login-grant" busy={create.isPending} label="Add grant" onCancel={onClose} disabled={!!problem} note={problem} />}
    >
      <form
        id="login-grant"
        onSubmit={(e) => {
          e.preventDefault();
          const at = Date.now();
          const wrong = formProblem(form, at);
          if (wrong) {
            toast(wrong, "error");
            return;
          }
          create.mutate(formBody(form, at), {
            onSuccess: () => {
              toast("Login grant added");
              onClose();
            },
            onError: (err) => toast(errorText(err), "error"),
          });
        }}
      >
        <div className="field">
          <label>For</label>
          <div className="flex min-w-0 items-center gap-2">
            <div className="seg shrink-0" role="group" aria-label="Person or group">
              <button type="button" className={form.who === "user" ? "on" : ""} aria-pressed={form.who === "user"} onClick={() => set({ who: "user" })}>
                Person
              </button>
              <button type="button" className={form.who === "group" ? "on" : ""} aria-pressed={form.who === "group"} onClick={() => set({ who: "group" })}>
                Group
              </button>
            </div>
            <div className="min-w-0 flex-1">
              {form.who === "user" ? (
                <Select aria-label="Person" value={form.user} onChange={(e) => set({ user: e.target.value })}>
                  <option value="">{users.isPending ? "Loading people…" : "Choose a person…"}</option>
                  {extra && <option value={extra.id}>{extra.name}</option>}
                  {people.map((u) => (
                    <option key={u.id} value={u.id} data-code={u.kind === "service" ? "service account" : undefined}>
                      {u.display_name ? `${u.display_name} (${loginOf(u)})` : loginOf(u)}
                    </option>
                  ))}
                </Select>
              ) : (
                <Select aria-label="Group" value={form.group} onChange={(e) => set({ group: e.target.value })}>
                  <option value="">{groups.isPending ? "Loading groups…" : groups.data?.length ? "Choose a group…" : "No groups yet"}</option>
                  {(groups.data ?? []).map((g) => (
                    <option key={g.id} value={g.id} data-code={`${g.members.length} member${g.members.length === 1 ? "" : "s"}`}>
                      {g.name}
                    </option>
                  ))}
                </Select>
              )}
            </div>
          </div>
          <Failed what={form.who === "user" ? "people" : "groups"} error={form.who === "user" ? users.error : groups.error} />
          <span className="help">They also need a role that includes terminals there; a grant does not give one.</span>
        </div>

        <div className="field">
          <label>Where</label>
          <ScopePicker idx={idx} value={form.scope} onChange={(scope) => set({ scope })} height={180} kinds={GRANT_SCOPES} />
          <span className="help flex h-5 min-w-0 items-center">{form.scope ? <ScopeLabel idx={idx} scope={{ kind, id }} /> : "On a node, or on every node below what you pick."}</span>
        </div>

        <div className="field">
          <label htmlFor="lg-accounts">Accounts</label>
          <ChipInput
            id="lg-accounts"
            label="Accounts"
            values={form.accounts}
            onChange={(accounts) => set({ accounts })}
            split={splitAccounts}
            problem={accountProblem}
            suggestions={reported}
            placeholder="deploy"
            help={node ? "Type a name, or pick one the node knows." : "Type a name and press Enter."}
          />
          <Switch checked={form.anyAccount} onChange={(anyAccount) => set({ anyAccount })} label="Any other ordinary account" />
          <span className="help">Never root, nor an account with full sudo or in the docker group: add those by name.</span>
        </div>

        <div className="field">
          <label htmlFor="lg-default">Default account</label>
          <input id="lg-default" className="input mono" autoCapitalize="none" spellCheck={false} list="lg-defaults" placeholder="None" value={form.defaultAccount} onChange={(e) => set({ defaultAccount: e.target.value })} />
          <datalist id="lg-defaults">
            {defaults.map((a) => (
              <option key={a} value={a} />
            ))}
          </datalist>
          <span className="help">Used when nobody names one. A single account is the default anyway.</span>
        </div>

        <div className="field">
          <label>Commands</label>
          <Switch
            checked={form.onlyCommands}
            onChange={(onlyCommands) => set({ onlyCommands })}
            disabled={form.sshTunnel && !form.onlyCommands}
            title={form.sshTunnel ? "An SSH tunnel allows every command, so it cannot be limited to a list" : undefined}
            label="Only these commands"
          />
          {form.onlyCommands && (
            <textarea className="input" aria-label="Commands, one per line" rows={3} spellCheck={false} placeholder={"systemctl restart shop\ndocker ps"} value={form.commands} onChange={(e) => set({ commands: e.target.value })} />
          )}
          <span className="help">{form.onlyCommands ? "One per line, exactly as they are run. There is no shell." : "Without a list: a shell and every command."}</span>
        </div>

        <div className="field">
          <label>SSH port</label>
          <Switch
            checked={form.sshTunnel}
            onChange={(sshTunnel) => set({ sshTunnel })}
            disabled={form.onlyCommands && !form.sshTunnel}
            title={form.onlyCommands ? "An SSH tunnel allows every command, so it does not go with a list" : undefined}
            label="SSH port tunnels"
          />
          <span className={form.sshTunnel ? "xs t-warn" : "help"}>Through such a tunnel Forge sees neither the account nor the commands.</span>
        </div>

        <div className="field">
          <label>Expires</label>
          <Select aria-label="Expires" value={form.expiry} onChange={(e) => set({ expiry: e.target.value as Expiry })}>
            {EXPIRIES.map((x) => (
              <option key={x.id} value={x.id}>
                {x.label}
              </option>
            ))}
          </Select>
          {form.expiry === "custom" && <input className="input" type="datetime-local" aria-label="Expires on" value={form.until} onChange={(e) => set({ until: e.target.value })} />}
        </div>
      </form>
    </Drawer>
  );
}

function Failed({ what, error }: { what: string; error: unknown }) {
  return error ? (
    <span className="xs t-bad">
      Could not list {what}: {errorText(error)}
    </span>
  ) : null;
}
