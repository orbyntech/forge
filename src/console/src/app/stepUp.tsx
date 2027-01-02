import { Suspense, createContext, lazy, useCallback, useContext, useEffect, useRef, useState, type ReactNode } from "react";

import { setStepUpHandler } from "../api/client";
import { useMe } from "../api/hooks";
import { Boundary } from "../components/Boundary";

const StepUpDialog = lazy(() => import("./StepUpDialog").then((m) => ({ default: m.StepUpDialog })));

interface Ctx {
  /** Ensures the session is MFA-verified, asking for a code if needed. */
  ensureMfa(reason?: string): Promise<boolean>;
  /** Always asks, also where the server requires no MFA and every session counts as verified. */
  verify(reason: string): Promise<boolean>;
}

const StepUpContext = createContext<Ctx>({ ensureMfa: async () => true, verify: async () => false });

/**
 * Step-up MFA: sensitive actions (packages, terminals, proxies…) need an
 * MFA-verified sign-in. Instead of failing, the console asks for an
 * authenticator code, upgrades the session and retries.
 */
export function StepUpProvider({ children }: { children: ReactNode }) {
  const me = useMe().data;
  const [ask, setAsk] = useState<{ reason: string } | null>(null);
  const pending = useRef<((ok: boolean) => void)[]>([]);

  const prompt = useCallback((reason: string) => {
    setAsk({ reason });
    return new Promise<boolean>((resolve) => pending.current.push(resolve));
  }, []);

  const finish = (ok: boolean) => {
    for (const r of pending.current.splice(0)) r(ok);
    setAsk(null);
  };

  useEffect(() => {
    setStepUpHandler(prompt);
    return () => setStepUpHandler(undefined);
  }, [prompt]);

  const ensureMfa = useCallback(
    async (reason = "This needs an MFA-verified sign-in.") => (me?.mfa ? true : prompt(reason)),
    [me?.mfa, prompt],
  );

  return (
    <StepUpContext.Provider value={{ ensureMfa, verify: prompt }}>
      {children}
      {ask && (
        <Boundary label="the sign-in check">
          <Suspense>
            <StepUpDialog reason={ask.reason} onDone={finish} />
          </Suspense>
        </Boundary>
      )}
    </StepUpContext.Provider>
  );
}

export const useStepUp = () => useContext(StepUpContext);
