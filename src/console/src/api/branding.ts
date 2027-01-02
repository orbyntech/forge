// The console's branding (D-299): its name, titles and logo. Reading is
// public, so the sign-in page shows it; changing it needs `system.update` on
// the platform with an MFA-verified session.
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect } from "react";

import { api, get } from "./client";
import { useAction } from "./hooks";
import { serverKeys } from "./server";

export interface BrandingTexts {
  app_name: string;
  tagline: string;
  browser_title: string;
  login_message: string;
}

export interface Branding extends BrandingTexts {
  /** The uploaded logo's id; null for Forge's own. */
  logo: string | null;
  /** Whether emails can show the uploaded logo. */
  logo_in_email: boolean;
  custom: boolean;
  defaults: BrandingTexts;
}

/** A change: an empty text goes back to Forge's own; leave `logo` out to keep it, "" removes it. */
interface BrandingBody extends BrandingTexts {
  logo?: string;
  /** The new logo as a square PNG: mail clients do not show SVG. */
  email_logo?: string;
}

const DEFAULTS: BrandingTexts = { app_name: "Orbyn Forge", tagline: "control plane", browser_title: "Orbyn Forge", login_message: "Sign in to your control plane" };
const KEY = ["branding"] as const;
const STORED = "forge.branding";

const str = (v: unknown, or: string) => (typeof v === "string" ? v : or);

const texts = (v: Record<string, unknown>, or: BrandingTexts): BrandingTexts => ({
  app_name: str(v.app_name, or.app_name),
  tagline: str(v.tagline, or.tagline),
  browser_title: str(v.browser_title, or.browser_title),
  login_message: str(v.login_message, or.login_message),
});

/** An answer as a complete branding; Forge's own values stand in for what is missing. */
export function normBranding(raw: unknown): Branding {
  const v = (raw && typeof raw === "object" ? raw : {}) as Record<string, unknown>;
  const defaults = texts((v.defaults && typeof v.defaults === "object" ? v.defaults : {}) as Record<string, unknown>, DEFAULTS);
  return { ...texts(v, defaults), logo: typeof v.logo === "string" && v.logo ? v.logo : null, logo_in_email: v.logo_in_email === true, custom: v.custom === true, defaults };
}

/** The last branding this browser saw, so a reload does not flash Forge's own first. */
function remembered(): Branding {
  try {
    return normBranding(JSON.parse(localStorage.getItem(STORED) ?? "null"));
  } catch {
    return normBranding(null);
  }
}

export const logoUrl = (b: Branding) => (b.logo ? `/api/v1/branding/logo?v=${encodeURIComponent(b.logo)}` : null);

const useBrandingQuery = () =>
  useQuery({
    queryKey: KEY,
    queryFn: () => get<unknown>("/api/v1/branding").then(normBranding),
    initialData: remembered,
    initialDataUpdatedAt: 0,
    staleTime: 300_000,
    refetchInterval: false,
    // A server older than this console has no branding: Forge's own stays.
    retry: false,
  });

/** The branding in effect; never empty. */
export const useBranding = (): Branding => useBrandingQuery().data;

/** Keeps the tab's title and icon, and the remembered copy, in step with the branding. */
export function useBrandedPage(): void {
  const b = useBranding();
  const icon = logoUrl(b) ?? "/favicon.svg";
  useEffect(() => {
    document.title = b.browser_title;
  }, [b.browser_title]);
  useEffect(() => {
    const link = document.querySelector<HTMLLinkElement>('link[rel="icon"]');
    if (!link || link.getAttribute("href") === icon) return;
    // The uploaded logo may be a PNG: let the browser read its type.
    link.removeAttribute("type");
    link.href = icon;
  }, [icon]);
  useEffect(() => {
    try {
      localStorage.setItem(STORED, JSON.stringify(b));
    } catch {
      // Private mode or a full store: the next load asks the server again.
    }
  }, [b]);
}

function useApplied<A>(send: (a: A) => Promise<unknown>) {
  const qc = useQueryClient();
  return useAction(async (a: A) => {
    const b = normBranding(await send(a));
    qc.setQueryData(KEY, b);
    return b;
  }, [serverKeys.all]);
}

export const useSetBranding = () => useApplied((body: BrandingBody) => api<unknown>("PUT", "/api/v1/server/branding", body));
export const useResetBranding = () => useApplied((_: void) => api<unknown>("DELETE", "/api/v1/server/branding"));
