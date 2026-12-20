import { createContext, useContext, useEffect, useMemo, useState, type ReactNode } from "react";

/** One breadcrumb: a label and, except for the current page, where it links. */
export interface Crumb {
  label: string;
  to?: string;
}

interface CrumbStore {
  crumbs: Crumb[] | null;
  set: (c: Crumb[] | null) => void;
}

const Ctx = createContext<CrumbStore>({ crumbs: null, set: () => undefined });

/** Holds the breadcrumbs the current page published for the top bar. */
export function CrumbsProvider({ children }: { children: ReactNode }) {
  const [crumbs, set] = useState<Crumb[] | null>(null);
  const value = useMemo(() => ({ crumbs, set }), [crumbs]);
  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}

/** The crumbs published by the page, or null when it published none. */
export const usePageCrumbs = () => useContext(Ctx).crumbs;

/**
 * Publishes the page's breadcrumb trail (e.g. Projects / WorkPilot /
 * production / api) to the top bar while the page is mounted. Without it the
 * top bar shows the nav label of the route.
 */
export function useCrumbs(crumbs: Crumb[]) {
  const { set } = useContext(Ctx);
  const key = crumbs.map((c) => `${c.label}\u0001${c.to ?? ""}`).join("\u0002");
  useEffect(() => {
    set(key ? key.split("\u0002").map((s) => {
      const [label = "", to = ""] = s.split("\u0001");
      return to ? { label, to } : { label };
    }) : null);
    return () => set(null);
  }, [key, set]);
}
