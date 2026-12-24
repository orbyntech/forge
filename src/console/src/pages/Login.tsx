import { useQueryClient } from "@tanstack/react-query";
import { Fingerprint, KeyRound, Loader2, RefreshCw, ShieldCheck } from "lucide-react";
import { useState, type FormEvent, type ReactNode } from "react";

import { capabilitiesQuery } from "../api/access";
import { useBranding } from "../api/branding";
import { ApiError, get, post } from "../api/client";
import { useVersion } from "../api/hooks";
import { keys } from "../api/keys";
import { beginPasskey } from "../api/passkeys";
import { landingPage } from "../app/nav";
import { BrandLogo } from "../components/branding/BrandLogo";
import { Button, Field, Input } from "../components/ui";
import { solveLoginChallenge } from "../lib/pow";
import { getPasskey, isPasskeyCancel, passkeyErrorText, passkeySupport } from "../lib/webauthn";
import { ForgotPassword } from "./PasswordRecovery";

/** The sign-in pages' frame (mockup login.html): a centred card with the brand and the version underneath. */
export function AuthShell({ children }: { children: ReactNode }) {
  const version = useVersion();
  const branding = useBranding();
  return (
    <main className="login">
      <div className="col" style={{ width: "min(400px, 100%)", gap: 10 }}>
        <div className="card" style={{ width: "100%" }}>
          <div className="brand" style={{ padding: "0 0 20px", position: "static", background: "none", backdropFilter: "none" }}>
            <BrandLogo />
            <div className="min-w-0 break-words">
              {branding.app_name}
              <small>{branding.login_message}</small>
            </div>
          </div>
          {children}
        </div>
        <div className="row xs faint" style={{ justifyContent: "center" }}>
          <ShieldCheck className="i" />
          <span>Every sign-in is checked and audited</span>
          {version.data?.version && <span className="mono">· v{version.data.version}</span>}
        </div>
      </div>
    </main>
  );
}

export function Login({ ssoEnabled, passwordReset }: { ssoEnabled: boolean; passwordReset: boolean }) {
  const [forgot, setForgot] = useState(false);
  return (
    <AuthShell>
      {forgot ? (
        <ForgotPassword available={passwordReset} onBack={() => setForgot(false)} />
      ) : (
        <SignInForm ssoEnabled={ssoEnabled} onForgot={() => setForgot(true)} />
      )}
    </AuthShell>
  );
}

function SignInForm({ ssoEnabled, onForgot }: { ssoEnabled: boolean; onForgot: () => void }) {
  const qc = useQueryClient();
  const [login, setLogin] = useState("");
  const [password, setPassword] = useState("");
  const [totp, setTotp] = useState("");
  const [needTotp, setNeedTotp] = useState(false);
  // The password was right and the account has a passkey: only that signs in.
  const [needPasskey, setNeedPasskey] = useState(false);
  const [error, setError] = useState<string>();
  const [busy, setBusy] = useState(false);
  const [keyBusy, setKeyBusy] = useState(false);
  const [checking, setChecking] = useState(false);
  // Image CAPTCHA after failed attempts (server-drawn PNG, single use).
  const [captcha, setCaptcha] = useState<{ id: string; image: string; length: number }>();
  const [captchaAnswer, setCaptchaAnswer] = useState("");
  const [captchaBusy, setCaptchaBusy] = useState(false);
  const support = passkeySupport();

  // Asks whether the next attempt needs a picture and fetches a new one.
  const loadCaptcha = async () => {
    setCaptchaBusy(true);
    try {
      const r = await get<{ required: boolean; id?: string; image?: string; length?: number }>(
        `/api/v1/auth/captcha?login=${encodeURIComponent(login)}`,
      );
      setCaptcha(r.required && r.id && r.image ? { id: r.id, image: r.image, length: r.length ?? 6 } : undefined);
    } catch {
      setCaptcha(undefined);
    } finally {
      setCaptchaAnswer("");
      setCaptchaBusy(false);
    }
  };

  // Same handling for every sign-in method: the server sets the session and
  // CSRF cookies; follow a same-site OAuth `next`, else load the console.
  const signedIn = async () => {
    const next = new URLSearchParams(location.search).get("next");
    // Only same-site OAuth authorize paths are followed (no open redirect).
    if (next?.startsWith("/oauth/")) return location.assign(next);
    if (location.pathname === "/") {
      // Someone who may only read logs starts there. Failing to find out only means the overview.
      const caps = await qc.fetchQuery({ ...capabilitiesQuery, staleTime: 0 }).catch(() => undefined);
      const start = landingPage(caps);
      if (start !== "/") history.replaceState(null, "", start);
    }
    await qc.invalidateQueries({ queryKey: keys.me });
  };

  const withPasskey = async () => {
    setKeyBusy(true);
    setError(undefined);
    try {
      const assertion = await getPasskey(await beginPasskey());
      await post("/api/v1/auth/passkey/finish", assertion);
      await signedIn();
    } catch (err) {
      if (!isPasskeyCancel(err)) {
        setError(err instanceof ApiError && err.status === 404 ? "This server does not support passkeys yet." : passkeyErrorText(err));
      }
    } finally {
      setKeyBusy(false);
    }
  };

  const submit = async (e: FormEvent) => {
    e.preventDefault();
    setBusy(true);
    setChecking(false);
    setError(undefined);
    try {
      // Every attempt needs a fresh, solved challenge (single use).
      const attempt = async () => {
        const answer = await solveLoginChallenge(login, () => setChecking(true));
        setChecking(false);
        await post("/api/v1/auth/login", {
          login,
          password,
          totp: needTotp ? totp : undefined,
          ...answer,
          ...(captcha ? { captcha_id: captcha.id, captcha_answer: captchaAnswer } : {}),
        });
      };
      try {
        await attempt();
      } catch (err) {
        // A challenge that expired or became harder meanwhile: once more.
        if (err instanceof ApiError && (err.code === "challenge_failed" || err.code === "challenge_required")) await attempt();
        else throw err;
      }
      await signedIn();
    } catch (err) {
      if (err instanceof ApiError && err.code === "mfa_required") setNeedTotp(true);
      else if (err instanceof ApiError && err.code === "passkey_required") {
        setNeedPasskey(true);
        // Some browsers want a click of its own; the button below is that.
        if (support.ok) await withPasskey();
      }
      else {
        setError(
          err instanceof ApiError && err.code === "captcha_required"
            ? "Type the characters in the picture to continue."
            : err instanceof Error
              ? err.message
              : "Sign-in failed",
        );
        // Every answer uses the picture up; after a failure the next attempt may need one.
        await loadCaptcha();
      }
    } finally {
      setBusy(false);
      setChecking(false);
    }
  };

  return (
    <form onSubmit={submit} className="w-full space-y-4">
      <Field label="Username or email">
        <Input autoComplete="username" autoCapitalize="none" spellCheck={false} required autoFocus value={login} onChange={(e) => setLogin(e.target.value)} />
      </Field>
      <Field label="Password">
        <Input type="password" autoComplete="current-password" required value={password} onChange={(e) => setPassword(e.target.value)} />
        <button type="button" className="linkbtn mt-1" onClick={onForgot}>
          Forgot password?
        </button>
      </Field>
      {needTotp && (
        <Field label="One-time code" hint="From your authenticator app">
          <Input inputMode="numeric" autoComplete="one-time-code" pattern="[0-9]{6}" autoFocus value={totp} onChange={(e) => setTotp(e.target.value)} />
        </Field>
      )}
      {captcha && (
        <Field label="Characters in the picture" hint="Letters and digits, not case-sensitive. No audio alternative yet.">
          <div className="flex items-center gap-2">
            <img src={captcha.image} alt="Picture of characters to type (security check)" width={220} height={80} className="rounded-md border border-line bg-white" />
            <Button type="button" title="New picture" aria-label="New picture" disabled={captchaBusy} onClick={() => void loadCaptcha()}>
              <RefreshCw className={`size-4 ${captchaBusy ? "animate-spin" : ""}`} />
            </Button>
          </div>
          <Input
            className="mt-2"
            required
            autoComplete="off"
            autoCapitalize="characters"
            spellCheck={false}
            maxLength={captcha.length + 4}
            value={captchaAnswer}
            onChange={(e) => setCaptchaAnswer(e.target.value)}
          />
        </Field>
      )}
      {needPasskey && (
        <div role="status" className="hint">
          <span className="grow">
            {support.ok
              ? "Your account has a passkey. Verify it to finish signing in."
              : `Your account has a passkey, which cannot be used here: ${support.reason} Open the console at the address you registered it on.`}
          </span>
        </div>
      )}
      {error && (
        <div role="alert" className="hint bad">
          <span className="grow">{error}</span>
        </div>
      )}
      <button type="submit" className={needPasskey ? "btn" : "btn pri"} disabled={busy || keyBusy} style={{ width: "100%", height: 40 }}>
        {busy && <Loader2 className="i animate-spin" />}
        {busy ? (checking ? "Checking your browser…" : "Signing in…") : "Sign in"}
      </button>
      <div className="flex items-center gap-3 text-2xs tracking-wide text-faint uppercase" aria-hidden>
        <span className="h-px flex-1 bg-line" />
        or
        <span className="h-px flex-1 bg-line" />
      </div>
      <div>
        <button type="button" className={needPasskey ? "btn pri" : "btn"} style={{ width: "100%", height: 38 }} disabled={!support.ok || busy || keyBusy} title={support.ok ? undefined : support.reason} onClick={() => void withPasskey()}>
          {keyBusy ? <Loader2 className="i animate-spin" /> : <Fingerprint className="i" />}
          {keyBusy ? "Waiting for your passkey…" : "Sign in with a passkey"}
        </button>
        {!support.ok && <p className="mt-1.5 text-center text-xs text-muted">{support.reason}</p>}
      </div>
      {ssoEnabled && (
        <a href="/api/v1/auth/oidc/login" className="btn" style={{ width: "100%", height: 38 }}>
          <KeyRound className="i" /> Sign in with SSO
        </a>
      )}
    </form>
  );
}
