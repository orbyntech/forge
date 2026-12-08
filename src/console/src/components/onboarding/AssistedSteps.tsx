// The steps of assisted onboarding, each on the form's one state object:
// where the machine is, its host key, the login and how the credential is kept.

import { Link } from "@tanstack/react-router";
import { Fingerprint, KeyRound, Lock } from "lucide-react";

import type { HostKey } from "../../api/types";
import { Button, Field, Input, Select, TextArea } from "../ui";
import { StepHeading, type TerminalAccount } from "./parts";

/** The assisted form's fields; the host key, its confirmation and the job are steps, not fields. */
export interface AssistedForm {
  host: string;
  port: number;
  username: string;
  method: "password" | "private_key";
  secret: string;
  passphrase: string;
  sudoPassword: string;
  cluster: string;
  env: string;
  keep: boolean;
  account: TerminalAccount;
}

/** The form object and its merging setter, as `useForm` returns them. */
interface FormProps {
  f: AssistedForm;
  set: (patch: Partial<AssistedForm>) => void;
}

/** Why assisted onboarding is closed: the session is not MFA-verified. */
export function MfaRequired() {
  return (
    <div className="rounded-lg border border-warn/40 bg-warn-soft p-4 text-warn">
      <div className="flex items-center gap-2 font-medium">
        <Lock className="size-4" /> MFA required
      </div>
      <p className="mt-1">
        Handing Forge a server login is a sensitive action, so it needs an
        MFA-verified session.{" "}
        <Link
          to="/profile/$section"
          params={{ section: "security" }}
          className="underline"
        >
          Enable MFA
        </Link>
        , sign out and sign in again with your code. The manual installer
        works without it.
      </p>
    </div>
  );
}

/** Step 1: the host and port, and the button that fetches its SSH host key. */
export function HostStep({ f, set, done, pending, onCheck }: FormProps & { done: boolean; pending: boolean; onCheck: () => void }) {
  const { host, port } = f;
  return (
    <section>
      <StepHeading n={1} title="Where is the machine?" done={done} />
      <form
        className="flex flex-wrap items-end gap-2"
        onSubmit={(e) => {
          e.preventDefault();
          onCheck();
        }}
      >
        <div className="min-w-56 flex-1">
          <Field label="Host or IP">
            <Input
              required
              value={host}
              onChange={(e) => set({ host: e.target.value })}
              placeholder="203.0.113.10 or vm1.example.com"
            />
          </Field>
        </div>
        <div className="w-24">
          <Field label="SSH port">
            <Input
              type="number"
              min={1}
              max={65535}
              value={port}
              onChange={(e) => set({ port: Number(e.target.value) })}
            />
          </Field>
        </div>
        <Button type="submit" disabled={pending}>
          <Fingerprint className="size-4" />{" "}
          {pending ? "Connecting…" : "Check host"}
        </Button>
      </form>
      <p className="mt-2 text-xs text-faint">
        Forge connects without logging in and shows you the server's SSH host
        key, so you can confirm it is the right machine.
      </p>
    </section>
  );
}

/** Step 2: the fetched host key and the operator's confirmation. */
export function HostKeyStep({ hostKey, confirmed, onConfirmed }: { hostKey: HostKey; confirmed: boolean; onConfirmed: (v: boolean) => void }) {
  return (
    <section>
      <StepHeading n={2} title="Confirm the host key" done={confirmed} />
      <div className="rounded-md border border-line bg-panel-2 p-3">
        <div className="text-xs text-muted">{hostKey.algorithm}</div>
        <div className="font-mono text-sm break-all">{hostKey.fingerprint}</div>
      </div>
      <label className="mt-3 flex items-start gap-2">
        <input
          type="checkbox"
          className="mt-1"
          checked={confirmed}
          onChange={(e) => onConfirmed(e.target.checked)}
        />
        <span>
          This fingerprint matches my server (check with{" "}
          <code className="font-mono text-xs">
            ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub
          </code>
          ). Forge will refuse any other key.
        </span>
      </label>
    </section>
  );
}

/** Step 3: the sudo-capable login and its password or key. */
export function LoginStep({ f, set }: FormProps) {
  const { username, method, secret, passphrase, sudoPassword } = f;
  return (
    <section>
      <StepHeading n={3} title="Login for a sudo-capable account" />
      <div className="grid gap-3 sm:grid-cols-2">
        <Field
          label="Username"
          hint="A normal user that can run sudo. Root login is not needed."
        >
          <Input
            required
            value={username}
            onChange={(e) => set({ username: e.target.value })}
            placeholder="ubuntu"
            autoComplete="off"
          />
        </Field>
        <Field label="Authentication">
          <Select
            value={method}
            onChange={(e) =>
              set({ method: e.target.value as "password" | "private_key" })
            }
          >
            <option value="password">Password</option>
            <option value="private_key">SSH private key</option>
          </Select>
        </Field>
      </div>
      <div className="mt-3 space-y-3">
        {method === "password" ? (
          <Field label="Password">
            <Input
              required
              type="password"
              value={secret}
              onChange={(e) => set({ secret: e.target.value })}
              autoComplete="new-password"
            />
          </Field>
        ) : (
          <>
            <Field label="Private key (OpenSSH format)">
              <TextArea
                required
                rows={5}
                value={secret}
                onChange={(e) => set({ secret: e.target.value })}
                placeholder="-----BEGIN OPENSSH PRIVATE KEY-----"
                spellCheck={false}
              />
            </Field>
            <Field label="Key passphrase (if any)">
              <Input
                type="password"
                value={passphrase}
                onChange={(e) => set({ passphrase: e.target.value })}
                autoComplete="new-password"
              />
            </Field>
          </>
        )}
        <Field
          label="Sudo password"
          hint={
            method === "password"
              ? "Leave empty if it is the same as the login password, or sudo needs none."
              : "Needed unless the user has passwordless sudo."
          }
        >
          <Input
            type="password"
            value={sudoPassword}
            onChange={(e) => set({ sudoPassword: e.target.value })}
            autoComplete="new-password"
          />
        </Field>
      </div>
    </section>
  );
}

/** How the credential is handled, and the choice to keep it. */
export function CredentialHandling({ f, set }: FormProps) {
  return (
    <section className="rounded-lg border border-line bg-panel-2/60 p-4">
      <div className="flex items-center gap-2 font-medium">
        <KeyRound className="size-4 text-accent" /> How the credential is
        handled
      </div>
      <ul className="mt-2 list-disc space-y-1 pl-5 text-muted">
        <li>
          Sealed with envelope encryption in the vault; never shown again
          or sent to the browser.
        </li>
        <li>
          Used once by the onboarding job to install the agent, then{" "}
          <strong>deleted automatically</strong> (or after 1 hour at
          most).
        </li>
        <li>
          After that, the node is managed only through its agent's mTLS
          certificate — not SSH.
        </li>
      </ul>
      <label className="mt-3 flex items-start gap-2">
        <input
          type="checkbox"
          className="mt-1"
          checked={f.keep}
          onChange={(e) => set({ keep: e.target.checked })}
        />
        <span>
          Keep the credential for repairs{" "}
          <span className="text-warn">(less secure)</span>
          <span className="block text-xs text-faint">
            You can delete it later from the credential vault.
          </span>
        </span>
      </label>
    </section>
  );
}
