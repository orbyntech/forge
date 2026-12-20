import * as Menu from "@radix-ui/react-dropdown-menu";
import { useQueryClient } from "@tanstack/react-query";
import { Link, useRouterState } from "@tanstack/react-router";
import { Activity, Bell, BookOpen, ChevronDown, ChevronLeft, KeyRound, LogOut, Menu as MenuIcon, Moon, Plus, Search, Settings, ShieldCheck, Sun, UserRound, Users } from "lucide-react";
import { Fragment } from "react";

import { useMyCapabilities } from "../api/access";
import { useAlarms } from "../api/alerts";
import { post } from "../api/client";
import { useJobs, useMe } from "../api/hooks";
import { loginOf } from "../api/users";
import { usePageCrumbs, type Crumb } from "../app/crumbs";
import { ALL_ITEMS } from "../app/nav";
import { usePrefs } from "../app/prefs";
import { UpdateBadge } from "./UpdateBadge";

const initials = (name: string) =>
  name
    .split(/[\s._@-]+/)
    .filter(Boolean)
    .slice(0, 2)
    .map((w) => w[0]!.toUpperCase())
    .join("") || "?";

/** The route's own crumb when the page published none: its nav label. */
function routeCrumbs(path: string): Crumb[] {
  const best = ALL_ITEMS.filter((i) => (i.to === "/" ? path === "/" : path === i.to || path.startsWith(`${i.to}/`))).sort((a, b) => b.to.length - a.to.length)[0];
  if (!best) return [{ label: "Orbyn Forge" }];
  return path === best.to ? [{ label: best.label }] : [{ label: best.label, to: best.to }, { label: decodeURIComponent(path.slice(best.to.length + 1).split("/")[0] ?? "") }];
}

/**
 * Top bar (redesign `header.top`): phone menu and back buttons, breadcrumbs,
 * the Ctrl+K search, new service, jobs, alerts and the account menu.
 */
export function Header({ onJobs, onMobileNav, onSearch }: { onJobs: () => void; onMobileNav: () => void; onSearch: () => void }) {
  const { theme, toggleTheme } = usePrefs();
  const me = useMe();
  const qc = useQueryClient();
  const path = useRouterState({ select: (s) => s.location.pathname });
  const page = usePageCrumbs();
  const crumbs = page ?? routeCrumbs(path);
  const back = crumbs.length > 1 ? crumbs[crumbs.length - 2] : undefined;
  const jobs = useJobs();
  const caps = useMyCapabilities().data;
  const alarms = useAlarms(true, caps?.alerts_view === true).data;
  const running = (jobs.data ?? []).filter((j) => j.status === "running" || j.status === "queued").length;
  const firing = Array.isArray(alarms) ? alarms.length : 0;
  const name = me.data?.user.display_name ?? "";
  const role = String(me.data?.bindings?.[0]?.role ?? "");

  const signOut = async () => {
    await post("/api/v1/auth/logout");
    qc.clear();
    location.assign("/");
  };

  return (
    <header className="top">
      <button type="button" className="iconbtn only-phone" onClick={onMobileNav} aria-label="Open menu">
        <MenuIcon className="i" />
      </button>
      {back?.to && (
        <Link className="iconbtn only-phone" to={back.to} aria-label="Back">
          <ChevronLeft className="i" />
        </Link>
      )}
      <nav className="crumbs" aria-label="Breadcrumb">
        {crumbs.map((c, i) =>
          i === crumbs.length - 1 ? (
            <b key={i}>{c.label}</b>
          ) : (
            <Fragment key={i}>
              {c.to ? <Link to={c.to}>{c.label}</Link> : <span>{c.label}</span>}
              <span className="sep">/</span>
            </Fragment>
          ),
        )}
      </nav>
      <button type="button" className="search hide-phone" onClick={onSearch}>
        <Search className="i" />
        <span className="grow">Search or jump to…</span>
        <span className="kbd">Ctrl K</span>
      </button>
      <button type="button" className="iconbtn only-phone" onClick={onSearch} aria-label="Search">
        <Search className="i" />
      </button>
      <UpdateBadge />
      <Link className="iconbtn hide-phone" to="/services/new" title="New service">
        <Plus className="i" />
      </Link>
      <button type="button" className="iconbtn" onClick={onJobs} title={`Jobs (${running} active)`} aria-label={`Jobs (${running} active)`}>
        <Activity className="i" />
        {running > 0 && <span className="pip" style={{ background: "var(--color-accent)" }} />}
      </button>
      <Link className="iconbtn" to="/alerts" title={firing ? `${firing} firing alerts` : "Alerts"}>
        <Bell className="i" />
        {firing > 0 && <span className="pip" />}
      </Link>
      <Menu.Root>
        <Menu.Trigger className="acct" aria-label="Account menu">
          <span className="avatar">{initials(name)}</span>
          <span className="acct-t">
            <b>{name || "…"}</b>
            <small>{role}</small>
          </span>
          <ChevronDown className="i" />
        </Menu.Trigger>
        <Menu.Portal>
          <Menu.Content align="end" sideOffset={6} className="pop pop-acct" style={{ position: "relative", width: 260 }}>
            <div className="acct-h">
              <span className="avatar" style={{ width: 38, height: 38 }}>
                {initials(name)}
              </span>
              <div className="min-w-0">
                <b>{name}</b>
                <div className="xs muted trunc">{me.data && loginOf(me.data.user)}</div>
                <span className={`badge xs ${me.data?.mfa ? "b-ok" : "b-warn"}`}>
                  <ShieldCheck className="i" />
                  {me.data?.mfa ? "MFA-verified session" : "Not MFA-verified"}
                </span>
              </div>
            </div>
            <div className="pop-b menu">
              <Menu.Item asChild>
                <Link to="/profile/$section" params={{ section: "general" }}>
                  <UserRound className="i" />
                  Profile
                </Link>
              </Menu.Item>
              <Menu.Item asChild>
                <Link to="/profile/$section" params={{ section: "security" }}>
                  <ShieldCheck className="i" />
                  Security & MFA
                </Link>
              </Menu.Item>
              <Menu.Item asChild>
                <Link to="/profile/$section" params={{ section: "tokens" }}>
                  <KeyRound className="i" />
                  API tokens
                </Link>
              </Menu.Item>
              <Menu.Item asChild>
                <button type="button" onClick={toggleTheme}>
                  {theme === "light" ? <Moon className="i" /> : <Sun className="i" />}
                  {theme === "light" ? "Dark" : "Light"} theme
                </button>
              </Menu.Item>
              <hr />
              <Menu.Item asChild>
                <Link to="/team">
                  <Users className="i" />
                  Team & access
                </Link>
              </Menu.Item>
              <Menu.Item asChild>
                <Link to="/settings">
                  <Settings className="i" />
                  Settings
                </Link>
              </Menu.Item>
              <Menu.Item asChild>
                <a href="/docs/" target="_blank" rel="noreferrer">
                  <BookOpen className="i" />
                  Documentation
                </a>
              </Menu.Item>
              <hr />
              <Menu.Item asChild>
                <button type="button" className="danger" onClick={() => void signOut()}>
                  <LogOut className="i" />
                  Sign out
                </button>
              </Menu.Item>
            </div>
          </Menu.Content>
        </Menu.Portal>
      </Menu.Root>
    </header>
  );
}
