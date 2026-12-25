import { useSearch } from "@tanstack/react-router";
import { ShieldCheck } from "lucide-react";
import { useState } from "react";

import { useMe } from "../api/hooks";
import { useStepUp } from "../app/stepUp";
import { BrandLine } from "../components/branding/BrandLogo";
import { Button } from "../components/ui";
import { appSignInPath } from "../lib/appSignIn";

/**
 * `forge auth step-up --browser`: verifies the person here (a passkey or a
 * code), then returns to the app's sign-in. Rendered without the console shell.
 */
export function StepUp() {
  const { next } = useSearch({ from: "/step-up" });
  const me = useMe(false).data;
  const { verify } = useStepUp();
  const [busy, setBusy] = useState(false);
  const target = appSignInPath(next);

  const go = async () => {
    if (!target) return;
    setBusy(true);
    if (await verify("The Forge CLI asks for an MFA-verified sign-in.")) window.location.assign(target);
    else setBusy(false);
  };

  return (
    <main className="grid min-h-screen place-items-center bg-bg px-4 py-8">
      <div className="w-full max-w-md">
        <BrandLine />
        <section className="space-y-4 rounded-lg border border-line bg-panel p-5 text-sm-dense shadow-[var(--shadow-card)]">
          <div className="flex items-center gap-2">
            <ShieldCheck className="size-4 text-accent" />
            <h1 className="text-base font-semibold">Verify it's you</h1>
          </div>
          {target ? (
            <>
              <p>
                The Forge CLI on this computer asks to run MFA-protected actions
                {me ? (
                  <>
                    {" "}
                    as <b>{me.user.username ?? me.user.email}</b>
                  </>
                ) : null}
                .
              </p>
              <p className="text-muted">
                Continue only if you just ran <code>forge auth step-up --browser</code>.
              </p>
              <Button variant="primary" className="w-full" disabled={busy} onClick={() => void go()}>
                Verify and continue
              </Button>
            </>
          ) : (
            <p role="alert">
              This link is incomplete. Run <code>forge auth step-up --browser</code> again.
            </p>
          )}
        </section>
      </div>
    </main>
  );
}
