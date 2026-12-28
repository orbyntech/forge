import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { StrictMode, Suspense, lazy } from "react";
import { createRoot } from "react-dom/client";

import { useBrandedPage } from "./api/branding";
import { useCapabilities, useMe } from "./api/hooks";
import { PrefsProvider } from "./app/prefs";
import { NamedRouter } from "./app/NamedRouter";
import { ToastProvider } from "./app/toast";
import "./styles.css";
import { installInputModality } from "./app/inputModality";
import { installStaleBuildHandler } from "./app/staleBuild";

// Most visits have a session already, and need neither.
const Login = lazy(() => import("./pages/Login").then((m) => ({ default: m.Login })));
const ResetPassword = lazy(() => import("./pages/PasswordRecovery").then((m) => ({ default: m.ResetPassword })));

installStaleBuildHandler();
installInputModality();

const queryClient = new QueryClient({
  defaultOptions: {
    // Live updates arrive over the WebSocket; polling is only a fallback.
    queries: { staleTime: 10_000, refetchInterval: 30_000, refetchOnWindowFocus: true },
  },
});

const Loading = () => <div className="grid h-screen place-items-center text-muted">Loading…</div>;

/** Shows the login page until a session exists, then the routed console. */
function Gate() {
  useBrandedPage();
  const me = useMe();
  const caps = useCapabilities();
  // A password reset link works signed in or not (#57).
  if (location.pathname === "/reset-password") return <ResetPassword />;
  if (me.isLoading) return <Loading />;
  if (!me.data) {
    const on = (id: string) => caps.data?.capabilities.some((c) => c.id === id && c.enabled) ?? false;
    return <Login ssoEnabled={on("auth.oidc")} passwordReset={on("auth.password_reset")} />;
  }
  return <NamedRouter />;
}

const root = document.getElementById("root");
if (root) {
  createRoot(root).render(
    <StrictMode>
      <QueryClientProvider client={queryClient}>
        <PrefsProvider>
          <ToastProvider>
            <Suspense fallback={<Loading />}>
              <Gate />
            </Suspense>
          </ToastProvider>
        </PrefsProvider>
      </QueryClientProvider>
    </StrictMode>,
  );
}
