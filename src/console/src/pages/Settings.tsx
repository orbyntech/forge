import { ApiKeysPanel, BusinessSettingsPanel, InstancePanel, ServiceAccountsPanel, SignInPanel, useIsWorkspaceAdmin } from "../components/settings/SettingsSections";
import { MyTunnels } from "../components/tunnels/MyTunnels";
import { AiIntegrationsPanel } from "../components/AiIntegrations";
import { ConnectedAppsPanel, RegisteredConnectorsPanel } from "../components/ConnectedApps";
import { Navigate, useNavigate, useParams } from "@tanstack/react-router";
import { Building2, Cable, Fingerprint, KeyRound, Loader2, LockKeyhole, LogOut, type LucideIcon, Monitor, Moon, Pencil, PlugZap, Plus, Server, ShieldCheck, Sun, Trash2, UserRound } from "lucide-react";
import QRCode from "qrcode";
import { type ReactNode, useEffect, useState } from "react";

import { ApiError } from "../api/client";
import { useBeginTotp, useCapabilities, useChangePassword, useConfirmTotp, useMe, useUpdateProfile, useVersion } from "../api/hooks";
import { mfaMethodOn } from "../api/mfa";
import type { User } from "../api/types";
import { usePrefs } from "../app/prefs";
import { errorText, useToast } from "../app/toast";
import { Button, Confirm, Empty, ErrorNote, Field, Input, Modal, RowMenu, type RowAction, Skeleton, UnsavedBar, ago, time, useRowMenu } from "../components/ui";
import { Card, PageHead, Pill, TabBar } from "../components/ui/forge";
import { useCrumbs } from "../app/crumbs";
import { type BrowserSession, loginOf, useMySessions, useRevokeSession, useSignOut } from "../api/users";
import { type PasskeyInfo, useAddPasskey, usePasskeys, useRemovePasskey, useRenamePasskey } from "../api/passkeys";
import { isPasskeyCancel, passkeyErrorText, passkeySupport } from "../lib/webauthn";

function PasskeysPanel({ className = "" }: { className?: string }) {
  const me = useMe();
  const keys = usePasskeys(me.data?.session_kind !== "bearer");
  const toast = useToast();
  const support = passkeySupport();
  const allowed = mfaMethodOn(useCapabilities().data, "passkeys");
  const [adding, setAdding] = useState(false);
  const [name, setName] = useState("");
  // An account without MFA proves itself with its password (the server answers `password_required`).
  const [needPassword, setNeedPassword] = useState(false);
  const [password, setPassword] = useState("");
  const [renaming, setRenaming] = useState<PasskeyInfo>();
  const [newName, setNewName] = useState("");
  const [removing, setRemoving] = useState<PasskeyInfo>();
  const rm = useRowMenu();
  const keyActions = (k: PasskeyInfo): RowAction[] => [
    {
      label: "Rename",
      icon: Pencil,
      onSelect: () => {
        setNewName(k.name);
        setRenaming(k);
      },
    },
    { label: "Remove", icon: Trash2, danger: true, onSelect: () => setRemoving(k) },
  ];

  const add = useAddPasskey({
    onSuccess: () => {
      toast("Passkey added");
      setAdding(false);
      setPassword("");
    },
    onError: (e) => {
      if (e instanceof ApiError && e.code === "password_required") {
        // First time: ask for it in the form. After a wrong one, say so too.
        if (needPassword) toast("That password is not right", "error");
        setNeedPassword(true);
        setPassword("");
        return;
      }

      if (!isPasskeyCancel(e)) toast(passkeyErrorText(e), "error");
    },
  });
  const rename = useRenamePasskey({
    onSuccess: () => {
      toast("Passkey renamed");
      setRenaming(undefined);
    },
    onError: (e) => toast(errorText(e), "error"),
  });
  const remove = useRemovePasskey({
    onSuccess: () => {
      toast("Passkey removed");
      setRemoving(undefined);
    },
    onError: (e) => toast(errorText(e), "error"),
  });

  const data = keys.data;
  const items = data?.items ?? [];
  const unavailable = data ? !data.available : false;
  const bearer = me.data?.session_kind === "bearer";
  const why = unavailable ? "This server does not support passkeys yet." : bearer ? "Passkeys are added in the console, not with an API key." : !allowed ? "New passkeys are turned off on this server. The ones you have keep working." : !support.ok ? support.reason : undefined;
  const openAdd = () => {
    setName("");
    setPassword("");
    setAdding(true);
  };

  return (
    <Card
      title="Passkeys"
      sub="A passkey signs you in without a password and counts as MFA."
      className={className}
      flush
      aside={
        <Button onClick={openAdd} disabled={!!why || add.isPending} title={why}>
          <Plus className="size-4" /> Add passkey
        </Button>
      }
    >
      {why && !unavailable && <p className="border-b border-line px-4 py-2 text-xs text-warn">{why}</p>}
      {keys.isLoading ? (
        <Skeleton rows={2} />
      ) : unavailable ? (
        <p className="px-4 py-3 text-sm-dense text-muted">{why}</p>
      ) : data?.error ? (
        <ErrorNote error={data.error} />
      ) : items.length === 0 ? (
        <Empty icon={<Fingerprint className="size-5" />} title="No passkeys yet">
          Add one to sign in with Touch ID, Windows Hello, your phone or a security key.
        </Empty>
      ) : (
        <ul className="divide-y divide-line">
          {items.map((k) => (
            <li key={k.id} className="flex items-center gap-3 px-4 py-2" {...rm.rowProps(keyActions(k), `Actions for ${k.name}`)}>
              <Fingerprint className="size-3.5 shrink-0 text-muted" />
              <span className="min-w-0 flex-1 truncate text-sm-dense font-medium" title={k.name}>
                {k.name}
              </span>
              <span className="hidden shrink-0 text-xs text-muted sm:inline" title={time(k.created_at)}>
                added {k.created_at ? ago(k.created_at) : "—"}
              </span>
              <span className="w-28 shrink-0 text-right text-xs text-muted" title={k.last_used_at ? time(k.last_used_at) : undefined}>
                {k.last_used_at ? `used ${ago(k.last_used_at)}` : "never used"}
              </span>
              <RowMenu label={`Actions for ${k.name}`} actions={keyActions(k)} />
            </li>
          ))}
        </ul>
      )}
      {rm.menu}

      <Modal open={adding} onOpenChange={(o) => !add.isPending && setAdding(o)} title="Add a passkey" description="Your browser asks you to confirm with your device or security key.">
        <form
          className="space-y-4"
          onSubmit={(e) => {
            e.preventDefault();
            add.mutate({ name: name.trim(), password: needPassword ? password : undefined });
          }}
        >
          <Field label="Name" hint="So you can tell your passkeys apart.">
            <Input autoFocus required maxLength={60} placeholder="MacBook Touch ID" value={name} onChange={(e) => setName(e.target.value)} />
          </Field>
          {needPassword && (
            <Field label="Current password" hint="Your account has no MFA yet, so confirm it's you with your password.">
              <Input type="password" autoComplete="current-password" required autoFocus value={password} onChange={(e) => setPassword(e.target.value)} />
            </Field>
          )}
          <div className="flex justify-end gap-2">
            <Button type="button" variant="ghost" onClick={() => setAdding(false)} disabled={add.isPending}>
              Cancel
            </Button>
            <Button type="submit" variant="primary" disabled={add.isPending || !name.trim() || (needPassword && !password)}>
              {add.isPending && <Loader2 className="size-4 animate-spin" />}
              {add.isPending ? "Waiting for your device…" : "Continue"}
            </Button>
          </div>
        </form>
      </Modal>

      <Modal open={!!renaming} onOpenChange={(o) => !o && setRenaming(undefined)} title="Rename passkey">
        <form
          className="space-y-4"
          onSubmit={(e) => {
            e.preventDefault();
            if (renaming) rename.mutate({ id: renaming.id, name: newName.trim() });
          }}
        >
          <Field label="Name">
            <Input autoFocus required maxLength={60} value={newName} onChange={(e) => setNewName(e.target.value)} />
          </Field>
          <div className="flex justify-end gap-2">
            <Button type="button" variant="ghost" onClick={() => setRenaming(undefined)}>
              Cancel
            </Button>
            <Button type="submit" variant="primary" disabled={rename.isPending || !newName.trim() || newName.trim() === renaming?.name}>
              {rename.isPending && <Loader2 className="size-4 animate-spin" />}
              Save
            </Button>
          </div>
        </form>
      </Modal>

      <Confirm
        open={!!removing}
        onOpenChange={(o) => !o && setRemoving(undefined)}
        title="Remove passkey?"
        body={
          removing ? (
            <>
              <strong className="text-fg">{removing.name}</strong> can no longer sign you in or verify sensitive actions.
              {items.length === 1 && !me.data?.mfa_enrolled
                ? " It is your only passkey and you have no authenticator app: you will sign in with your password only."
                : " Your password and other sign-in methods keep working."}
            </>
          ) : (
            ""
          )
        }
        confirmLabel="Remove"
        busy={remove.isPending}
        onConfirm={() => removing && remove.mutate(removing.id)}
      />
    </Card>
  );
}

function MfaSetup() {
  const me = useMe();
  const begin = useBeginTotp();
  const confirm = useConfirmTotp();
  const toast = useToast();
  const [code, setCode] = useState("");
  const [password, setPassword] = useState("");
  const [qr, setQr] = useState<string>();
  const allowed = mfaMethodOn(useCapabilities().data, "totp");
  const secret = begin.data;

  useEffect(() => {
    if (secret) void QRCode.toDataURL(secret.otpauth_uri, { margin: 1, width: 180 }).then(setQr);
  }, [secret]);

  if (me.data?.mfa_enrolled) {
    return (
      <div className="flex items-center gap-2 p-4 text-ok">
        <ShieldCheck className="size-5" /> Authenticator app enrolled.
        {!me.data.mfa && <span className="text-warn">This session was not MFA-verified: sign in again with a code for sensitive actions.</span>}
      </div>
    );
  }

  if (!allowed) return <p className="p-4 text-muted">Authenticator apps are turned off on this server. Add a passkey below instead.</p>;

  return (
    <div className="space-y-4 p-4">
      {!secret ? (
        <>
          <p className="text-muted">Protect your account with a one-time code. Onboarding nodes with credentials and other sensitive actions require it.</p>
          <Button variant="primary" disabled={begin.isPending} onClick={() => begin.mutate(undefined, { onError: (e) => toast(errorText(e), "error") })}>
            {begin.isPending && <Loader2 className="size-4 animate-spin" />} Set up authenticator app
          </Button>
        </>
      ) : (
        <form
          className="flex flex-wrap items-start gap-6"
          onSubmit={(e) => {
            e.preventDefault();
            confirm.mutate(
              { secret: secret.secret, code, password: password || undefined },
              { onSuccess: () => toast("MFA enabled. Sign in again to get an MFA-verified session."), onError: (err) => toast(errorText(err), "error") },
            );
          }}
        >
          {qr && <img src={qr} alt="QR code for your authenticator app" className="rounded-md border border-line bg-white p-1" width={180} height={180} />}
          <div className="max-w-sm space-y-3">
            <p className="text-muted">Scan the code, or enter this key manually:</p>
            <div className="rounded-md bg-panel-2 p-2 font-mono text-xs break-all">{secret.secret}</div>
            <Field label="Code from the app">
              <Input required inputMode="numeric" pattern="[0-9]{6}" value={code} onChange={(e) => setCode(e.target.value)} autoComplete="one-time-code" />
            </Field>
            {!me.data?.user.oidc_subject && (
              <Field label="Current password" hint="Needed when this is your first sign-in factor (no passkey yet).">
                <Input type="password" autoComplete="current-password" value={password} onChange={(e) => setPassword(e.target.value)} />
              </Field>
            )}
            <Button type="submit" variant="primary" disabled={confirm.isPending}>
              Verify and enable
            </Button>
          </div>
        </form>
      )}
    </div>
  );
}

function AccountForm({ user }: { user: User }) {
  const update = useUpdateProfile();
  const toast = useToast();
  const [f, setF] = useState({ username: user.username ?? "", email: user.email ?? "", display_name: user.display_name });
  const namesChanged = f.username !== (user.username ?? "") || f.email !== (user.email ?? "");
  const changed = namesChanged || f.display_name !== user.display_name;
  const [currentPassword, setCurrentPassword] = useState("");

  return (
    <form
      className="space-y-3 p-4"
      onSubmit={(e) => {
        e.preventDefault();
        update.mutate(namesChanged && currentPassword ? { ...f, current_password: currentPassword } : f, {
          onSuccess: () => {
            setCurrentPassword("");
            toast("Account updated");
          },
          onError: (err) => toast(errorText(err), "error"),
        });
      }}
    >
      <Field label="Username" hint="Letters, digits, '.', '_' or '-'.">
        <Input
          autoCapitalize="none"
          spellCheck={false}
          autoComplete="username"
          pattern="[A-Za-z0-9][A-Za-z0-9._\-]{2,63}"
          required={!f.email}
          value={f.username}
          onChange={(e) => setF({ ...f, username: e.target.value })}
        />
      </Field>
      <Field label="Email" hint={user.email ? undefined : "Optional. Add one to also sign in with it."}>
        <Input type="email" autoComplete="email" required={!f.username} value={f.email} onChange={(e) => setF({ ...f, email: e.target.value })} />
      </Field>
      <Field label="Display name">
        <Input required maxLength={100} value={f.display_name} onChange={(e) => setF({ ...f, display_name: e.target.value })} />
      </Field>
      {namesChanged && !user.oidc_subject && (
        <Field label="Current password" hint="Changing how you sign in needs your password, or a step-up if you use MFA.">
          <Input type="password" autoComplete="current-password" value={currentPassword} onChange={(e) => setCurrentPassword(e.target.value)} />
        </Field>
      )}
      <UnsavedBar
        dirty={changed}
        saving={update.isPending}
        onDiscard={() => {
          setF({ username: user.username ?? "", email: user.email ?? "", display_name: user.display_name });
          setCurrentPassword("");
        }}
      />
    </form>
  );
}

function PasswordForm({ sso }: { sso: boolean }) {
  const change = useChangePassword();
  const toast = useToast();
  const empty = { current_password: "", new_password: "", repeat: "" };
  const [f, setF] = useState(empty);
  const mismatch = f.repeat !== "" && f.repeat !== f.new_password;

  if (sso) {
    return <p className="p-4 text-muted">This account signs in through single sign-on. Change your password with your identity provider.</p>;
  }
  return (
    <form
      className="space-y-3 p-4"
      onSubmit={(e) => {
        e.preventDefault();
        if (mismatch) return;
        change.mutate(
          { current_password: f.current_password, new_password: f.new_password },
          {
            onSuccess: () => {
              toast("Password changed");
              setF(empty);
            },
            onError: (err) => toast(errorText(err), "error"),
          },
        );
      }}
    >
      <Field label="Current password">
        <Input type="password" required autoComplete="current-password" value={f.current_password} onChange={(e) => setF({ ...f, current_password: e.target.value })} />
      </Field>
      <Field label="New password" hint="At least 12 characters.">
        <Input type="password" required minLength={12} autoComplete="new-password" value={f.new_password} onChange={(e) => setF({ ...f, new_password: e.target.value })} />
      </Field>
      <Field label="Repeat the new password" hint={mismatch ? <span className="text-bad">The passwords do not match.</span> : undefined}>
        <Input type="password" required minLength={12} autoComplete="new-password" value={f.repeat} onChange={(e) => setF({ ...f, repeat: e.target.value })} />
      </Field>
      <div className="flex justify-end">
        <Button type="submit" variant="primary" disabled={mismatch || change.isPending}>
          {change.isPending ? "Changing…" : "Change password"}
        </Button>
      </div>
    </form>
  );
}

interface Section {
  id: string;
  label: string;
  icon: LucideIcon;
  admin?: boolean;
}

const SECTIONS: Section[] = [
  { id: "general", label: "General", icon: UserRound },
  { id: "security", label: "Password & security", icon: ShieldCheck },
  { id: "tokens", label: "Tokens & API keys", icon: KeyRound },
  { id: "access", label: "Tunnels", icon: Cable },
  { id: "instance", label: "Instance", icon: Server, admin: true },
  { id: "sign-in", label: "Sign-in & MFA policy", icon: LockKeyhole, admin: true },
  { id: "business", label: "Business settings", icon: Building2, admin: true },
  { id: "connectors", label: "Connectors", icon: PlugZap, admin: true },
];

function AboutPanel() {
  const version = useVersion();
  const caps = useCapabilities();
  const list = caps.data?.capabilities ?? [];
  return (
    <Card title="About this control plane">
      <div className="col" style={{ gap: 10 }}>
        <div className="sm">
          Version <span className="mono">{version.data?.version ?? "—"}</span> · API {version.data?.api_versions?.length ? version.data.api_versions.join(", ") : "—"}
        </div>
        <div className="row wrap" style={{ gap: 4 }}>
          {list.length ? (
            list.map((c) => (
              <Pill key={c.id} tone={c.enabled ? "ok" : "line"}>
                {c.id}
              </Pill>
            ))
          ) : (
            <span className="xs faint">—</span>
          )}
        </div>
      </div>
    </Card>
  );
}

/** A short browser name from a user agent ("Firefox on Windows"); the raw string stays in the tooltip. */
function browserOf(ua: string): string {
  if (!ua) return "Unknown browser";
  const b = /Edg\//.test(ua) ? "Edge" : /Firefox\//.test(ua) ? "Firefox" : /Chrome\//.test(ua) ? "Chrome" : /Safari\//.test(ua) ? "Safari" : /forge-cli|curl/i.test(ua) ? "CLI" : "Browser";
  const os = /Windows/.test(ua) ? "Windows" : /Android/.test(ua) ? "Android" : /iPhone|iPad/.test(ua) ? "iOS" : /Mac OS X|Macintosh/.test(ua) ? "macOS" : /Linux/.test(ua) ? "Linux" : "";
  return os ? `${b} on ${os}` : b;
}

/** Your browser sessions (`GET /me/sessions`); signing one out ends it at once. */
function SessionsPanel() {
  const q = useMySessions();
  const revoke = useRevokeSession();
  const toast = useToast();
  const [ending, setEnding] = useState<BrowserSession | null>(null);
  const items = q.data?.items ?? [];

  return (
    <Card title="Browser sessions" sub="Where you are signed in. Signing a session out ends it right away; API keys are not affected." flush>
      {q.isPending ? (
        <Skeleton rows={2} />
      ) : q.isError ? (
        <ErrorNote error={q.error} />
      ) : !q.data?.available ? (
        <p className="sm muted" style={{ padding: "12px 16px", margin: 0 }}>
          This server does not list sessions yet. Update Forge to see and end them here.
        </p>
      ) : items.length === 0 ? (
        <p className="sm muted" style={{ padding: "12px 16px", margin: 0 }}>
          —
        </p>
      ) : (
        <ul className="divide-y divide-line">
          {items.map((x) => (
            <li key={x.id} className="row" style={{ padding: "9px 16px" }}>
              <Monitor className="i" />
              <span className="grow">
                <span className="row" style={{ gap: 6 }}>
                  <b className="trunc" title={x.user_agent || undefined}>
                    {browserOf(x.user_agent)}
                  </b>
                  {x.current && <Pill tone="ok">this browser</Pill>}
                </span>
                <span className="xs faint">
                  <span className="mono" style={{ userSelect: "all" }}>
                    {x.ip || "—"}
                  </span>
                  {" · signed in "}
                  <span title={x.created_at ? time(x.created_at) : undefined}>{x.created_at ? ago(x.created_at) : "—"}</span>
                </span>
              </span>
              <span className="sm muted hide-phone" title={x.last_seen ? time(x.last_seen) : undefined}>
                {x.last_seen ? `active ${ago(x.last_seen)}` : "—"}
              </span>
              {x.current ? (
                <span className="xs faint" title="Use Sign out at the top of this page">
                  current
                </span>
              ) : (
                <button type="button" className="btn sm danger" onClick={() => setEnding(x)}>
                  <LogOut className="i" />
                  <span className="hide-phone">Sign out</span>
                </button>
              )}
            </li>
          ))}
        </ul>
      )}
      {ending && (
        <Confirm
          open
          onOpenChange={(o) => !o && !revoke.isPending && setEnding(null)}
          title="Sign this session out?"
          body={`${browserOf(ending.user_agent)} at ${ending.ip || "an unknown address"} is signed out right away and has to sign in again.`}
          confirmLabel="Sign out"
          busy={revoke.isPending}
          onConfirm={() =>
            revoke.mutate(ending.id, {
              onSuccess: () => {
                toast("Session signed out");
                setEnding(null);
              },
              onError: (e) => toast(errorText(e), "error"),
            })
          }
        />
      )}
    </Card>
  );
}

const initials = (s: string) => {
  const w = s.trim().split(/[\s._@-]+/).filter(Boolean);
  return ((w[0]?.[0] ?? "") + (w.length > 1 ? (w[1]?.[0] ?? "") : (w[0]?.[1] ?? ""))).toUpperCase() || "?";
};

export function Settings() {
  const { section } = useParams({ from: "/profile/$section" });
  const navigate = useNavigate();
  const me = useMe();
  const signOut = useSignOut();
  const toast = useToast();
  const { theme, toggleTheme } = usePrefs();
  const admin = useIsWorkspaceAdmin();
  const current = SECTIONS.find((s) => s.id === section);
  useCrumbs([{ label: "Profile", to: "/profile/general" }, ...(current && current.id !== "general" ? [{ label: current.label }] : [])]);
  if (!current) return <Navigate to="/profile/$section" params={{ section: "general" }} replace />;

  const user = me.data?.user;
  const name = user ? user.display_name || loginOf(user) : "";
  let body: ReactNode;
  switch (current.id) {
    case "general":
      body = (
        <>
          <Card title="Your account" sub="Sign in with your username or your email." aside={me.data?.mfa ? <Pill tone="ok">MFA verified</Pill> : <Pill tone="warn">password only</Pill>} flush>
            {me.data ? <AccountForm key={me.data.user.id} user={me.data.user} /> : me.isError ? <ErrorNote error={me.error} /> : <Skeleton rows={3} />}
          </Card>
          <Card title="Appearance">
            <div className="setrow">
              <div className="grow">
                <b>Theme</b>
                <p>Light or dark, for this browser.</p>
              </div>
              <div className="seg" role="group" aria-label="Theme">
                <button type="button" className={theme === "light" ? "on" : ""} onClick={() => theme !== "light" && toggleTheme()}>
                  <Sun className="i" />
                  Light
                </button>
                <button type="button" className={theme === "dark" ? "on" : ""} onClick={() => theme !== "dark" && toggleTheme()}>
                  <Moon className="i" />
                  Dark
                </button>
              </div>
            </div>
          </Card>
        </>
      );
      break;
    case "security":
      body = (
        <>
          <Card title="Password" sub="Change the password you sign in with." flush>
            {me.data ? <PasswordForm sso={!!me.data.user.oidc_subject} /> : me.isError ? <ErrorNote error={me.error} /> : <Skeleton rows={3} />}
          </Card>
          <Card title="Multi-factor authentication" sub="Updates, terminals, packages and other sensitive actions need an MFA-verified session." flush>
            <MfaSetup />
          </Card>
          <PasskeysPanel />
          <SessionsPanel />
        </>
      );
      break;
    case "tokens":
      body = (
        <>
          <ApiKeysPanel />
          <ServiceAccountsPanel />
          <AiIntegrationsPanel />
          <ConnectedAppsPanel />
        </>
      );
      break;
    case "access":
      body = <MyTunnels />;
      break;
    default:
      body = !admin ? (
        <Card title={current.label}>
          <p className="sm muted" style={{ margin: 0 }}>
            Workspace settings are for administrators. Ask one to change them.
          </p>
        </Card>
      ) : current.id === "instance" ? (
        <>
          <InstancePanel />
          <AboutPanel />
        </>
      ) : current.id === "sign-in" ? (
        <SignInPanel />
      ) : current.id === "business" ? (
        <BusinessSettingsPanel />
      ) : (
        <RegisteredConnectorsPanel />
      );
  }

  return (
    <>
      <PageHead
        title={
          <span className="row" style={{ gap: 12 }}>
            <span className="avatar" style={{ width: 44, height: 44, fontSize: 15 }} aria-hidden>
              {initials(name || "?")}
            </span>
            <span className="trunc">{name || "Profile"}</span>
          </span>
        }
        sub={user ? [user.email, user.username].filter(Boolean).join(" · ") || loginOf(user) : undefined}
        actions={
          <button type="button" className="btn danger" disabled={signOut.isPending} onClick={() => signOut.mutate(undefined, { onError: (e) => toast(errorText(e), "error") })}>
            {signOut.isPending ? <Loader2 className="i animate-spin" /> : <LogOut className="i" />}
            Sign out
          </button>
        }
      />
      <TabBar
        label="Profile sections"
        value={current.id}
        onChange={(id) => void navigate({ to: "/profile/$section", params: { section: id } })}
        tabs={SECTIONS.filter((s) => !s.admin || admin).map((s) => ({ id: s.id, label: s.label, icon: <s.icon className="i" /> }))}
      />
      <div className="col" key={current.id}>
        {body}
      </div>
    </>
  );
}
