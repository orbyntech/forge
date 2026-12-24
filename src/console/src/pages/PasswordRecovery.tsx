// Forgot password (#57): the request form on the sign-in page and the page
// a reset link opens (`/reset-password#token=…`). The token lives in the URL
// fragment, which browsers never send to the server; the page removes it
// from the address bar and sends it only in request bodies.
import { ArrowLeft, CheckCircle2, MailCheck } from "lucide-react";
import { useEffect, useState, type FormEvent } from "react";

import { ApiError } from "../api/client";
import { beginPasskey } from "../api/passkeys";
import { confirmPasswordReset, requestPasswordReset, useResetLink } from "../api/server";
import { errorText } from "../app/toast";
import { Button, Field, Input, Mono } from "../components/ui";
import { solveLoginChallenge } from "../lib/pow";
import { getPasskey, passkeyErrorText, passkeySupport } from "../lib/webauthn";
import { AuthShell } from "./Login";

/** Shortest password the server accepts (forge_identity::password::MIN_LENGTH). */
const MIN_PASSWORD = 12;

function Alert({ children }: { children: string }) {
  return (
    <div role="alert" className="hint bad">
      <span className="grow">{children}</span>
    </div>
  );
}

function BackLink({ onClick, label = "Back to sign in" }: { onClick: () => void; label?: string }) {
  return (
    <button type="button" className="linkbtn inline-flex items-center gap-1" onClick={onClick}>
      <ArrowLeft className="size-3.5" /> {label}
    </button>
  );
}

/** "Forgot password?" on the sign-in page. `available`: the server can email reset links. */
export function ForgotPassword({ available, onBack }: { available: boolean; onBack: () => void }) {
  const [form, setForm] = useState({ login: "", busy: false, sent: "", error: "" });

  const submit = async (e: FormEvent) => {
    e.preventDefault();
    setForm((f) => ({ ...f, busy: true, error: "" }));
    try {
      const answer = await solveLoginChallenge(form.login);
      const r = await requestPasswordReset({ login: form.login.trim(), ...answer });
      setForm((f) => ({ ...f, busy: false, sent: r.message }));
    } catch (err) {
      setForm((f) => ({ ...f, busy: false, error: errorText(err) }));
    }
  };

  if (!available) {
    return (
      <div className="w-full space-y-4">
        <div>
          <h1 className="text-base font-semibold">Forgot your password?</h1>
          <p className="mt-1 text-muted">
            This server does not send password reset emails. Ask a Forge administrator to help you, or, with root on the
            server host, run <Mono>forge-server reset-password &lt;login&gt; --generate</Mono>.
          </p>
        </div>
        <BackLink onClick={onBack} />
      </div>
    );
  }

  if (form.sent) {
    return (
      <div className="w-full space-y-4">
        <div className="flex items-start gap-3">
          <MailCheck className="mt-0.5 size-5 shrink-0 text-ok" />
          <div>
            <h1 className="text-base font-semibold">Check your email</h1>
            <p className="mt-1 text-muted">{form.sent}</p>
          </div>
        </div>
        <p className="text-xs text-muted">
          No email? The account may have no email address or sign in through single sign-on. Ask a Forge administrator.
        </p>
        <BackLink onClick={onBack} />
      </div>
    );
  }

  return (
    <form onSubmit={submit} className="w-full space-y-4">
      <div>
        <h1 className="text-base font-semibold">Forgot your password?</h1>
        <p className="text-muted">We email a link to set a new one to the address on your account.</p>
      </div>
      <Field label="Username or email">
        <Input
          autoComplete="username"
          autoCapitalize="none"
          spellCheck={false}
          required
          autoFocus
          value={form.login}
          onChange={(e) => setForm((f) => ({ ...f, login: e.target.value }))}
        />
      </Field>
      {form.error && <Alert>{form.error}</Alert>}
      <Button type="submit" variant="primary" disabled={form.busy} className="w-full py-2">
        {form.busy ? "Sending…" : "Email me a reset link"}
      </Button>
      <BackLink onClick={onBack} />
    </form>
  );
}

/** Reads the token from `#token=…` once. */
function tokenFromHash(): string {
  return new URLSearchParams(location.hash.replace(/^#/, "")).get("token") ?? "";
}

/** The page a reset link opens. */
export function ResetPassword() {
  const [token] = useState(tokenFromHash);
  const link = useResetLink(token);
  const [form, setForm] = useState({ password: "", again: "", totp: "", busy: false, done: false, error: "" });
  const support = passkeySupport();
  const toSignIn = () => location.assign("/");

  // Keep the token out of the address bar and the browser history.
  useEffect(() => {
    if (location.hash) history.replaceState(null, "", location.pathname);
  }, []);

  const submit = async (e: FormEvent) => {
    e.preventDefault();
    if (form.password !== form.again) return setForm((f) => ({ ...f, error: "The two passwords differ." }));
    setForm((f) => ({ ...f, busy: true, error: "" }));
    try {
      await confirmPasswordReset({
        token,
        new_password: form.password,
        totp: link.data?.mfa ? form.totp.trim() : undefined,
        passkey: link.data?.passkey ? await getPasskey(await beginPasskey()) : undefined,
      });
      setForm((f) => ({ ...f, busy: false, done: true }));
    } catch (err) {
      const text = err instanceof ApiError && err.code === "invalid_mfa" ? "That code is not valid. Try the current one." : passkeyErrorText(err);
      setForm((f) => ({ ...f, busy: false, error: text }));
    }
  };

  let body;
  if (!token || link.isError) {
    body = (
      <div className="space-y-4">
        <div>
          <h1 className="text-base font-semibold">This link does not work</h1>
          <p className="mt-1 text-muted">
            {link.isError && !(link.error instanceof ApiError && link.error.code === "invalid_grant")
              ? errorText(link.error)
              : "Reset links work once and for 30 minutes. Ask for a new one on the sign-in page."}
          </p>
        </div>
        <BackLink onClick={toSignIn} label="Go to sign in" />
      </div>
    );
  } else if (link.isLoading || !link.data) {
    body = <p className="text-muted">Checking the link…</p>;
  } else if (form.done) {
    body = (
      <div className="space-y-4">
        <div className="flex items-start gap-3">
          <CheckCircle2 className="mt-0.5 size-5 shrink-0 text-ok" />
          <div>
            <h1 className="text-base font-semibold">Password changed</h1>
            <p className="mt-1 text-muted">Every session of this account was signed out. Sign in with the new password.</p>
          </div>
        </div>
        <Button variant="primary" className="w-full py-2" onClick={toSignIn}>
          Sign in
        </Button>
      </div>
    );
  } else {
    body = (
      <form onSubmit={submit} className="space-y-4">
        <div>
          <h1 className="text-base font-semibold">Choose a new password</h1>
          <p className="text-muted">
            For <Mono>{link.data.login}</Mono>. At least {MIN_PASSWORD} characters; a few unrelated words work well.
          </p>
        </div>
        {/* Lets password managers file the new password under the right account. */}
        <input type="hidden" autoComplete="username" value={link.data.login} readOnly />
        <Field label="New password">
          <Input
            type="password"
            autoComplete="new-password"
            required
            minLength={MIN_PASSWORD}
            autoFocus
            value={form.password}
            onChange={(e) => setForm((f) => ({ ...f, password: e.target.value }))}
          />
        </Field>
        <Field label="Repeat it">
          <Input
            type="password"
            autoComplete="new-password"
            required
            value={form.again}
            onChange={(e) => setForm((f) => ({ ...f, again: e.target.value }))}
          />
        </Field>
        {link.data.mfa && (
          <Field label="One-time code" hint="This account uses an authenticator app: the link alone is not enough.">
            <Input
              inputMode="numeric"
              autoComplete="one-time-code"
              pattern="[0-9]{6}"
              required
              value={form.totp}
              onChange={(e) => setForm((f) => ({ ...f, totp: e.target.value }))}
            />
          </Field>
        )}
        {link.data.passkey && (
          <p className="text-xs text-muted">
            {support.ok
              ? "This account has a passkey: the link alone is not enough. Your browser asks for it when you continue."
              : `This account has a passkey, which cannot be used here. ${support.reason}`}
          </p>
        )}
        {form.error && <Alert>{form.error}</Alert>}
        <Button type="submit" variant="primary" disabled={form.busy || (link.data.passkey && !support.ok)} className="w-full py-2">
          {form.busy ? "Saving…" : "Set new password"}
        </Button>
      </form>
    );
  }

  return (
    <AuthShell>
      <div className="w-full">{body}</div>
    </AuthShell>
  );
}
