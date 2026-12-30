import { useNavigate, useRouterState } from "@tanstack/react-router";
import { BarChart3, CircleArrowUp, Database, Palette, PlugZap, Server } from "lucide-react";

import { type Capability, useMyCapabilities } from "../api/access";
import { capAllowed } from "../app/nav";

const TABS = [
  { to: "/settings", label: "Server", icon: Server, cap: "platform_settings" },
  { to: "/settings/branding", label: "Branding", icon: Palette, cap: "platform_settings" },
  { to: "/settings/datastore", label: "Data store", icon: Database, cap: "platform_settings" },
  { to: "/settings/analytics", label: "Analytics", icon: BarChart3, cap: ["platform_settings", "analytics_query"] },
  { to: "/admin/updates", label: "Updates", icon: CircleArrowUp, cap: "forge_updates" },
  { to: "/plugins", label: "Plugins", icon: PlugZap, cap: "plugins" },
] as const satisfies readonly { to: string; label: string; icon: unknown; cap: Capability | readonly Capability[] }[];

/** Tabs between the server-wide settings pages (mockup settings.html); a tab the caller may not open is left out. */
export function SettingsTabs() {
  const path = useRouterState({ select: (s) => s.location.pathname });
  const navigate = useNavigate();
  const caps = useMyCapabilities().data;
  return (
    <nav className="tabs" aria-label="Settings sections">
      {TABS.filter((t) => !caps || capAllowed(t.cap, caps)).map((t) => {
        const active = path === t.to;
        return (
          <button key={t.to} type="button" aria-current={active ? "page" : undefined} className={active ? "on" : ""} onClick={() => void navigate({ to: t.to })}>
            <t.icon className="i" />
            {t.label}
          </button>
        );
      })}
    </nav>
  );
}
