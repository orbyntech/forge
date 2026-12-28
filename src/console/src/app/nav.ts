import {
  Activity,
  Bell,
  Box,
  Boxes,
  Cable,
  CircleArrowUp,
  ClipboardCheck,
  Container,
  Folder,
  FolderLock,
  Globe,
  KeyRound,
  LayoutDashboard,
  LayoutGrid,
  LayoutTemplate,
  Logs,
  type LucideIcon,
  Network,
  PackageCheck,
  PlugZap,
  Server,
  ServerCog,
  Settings,
  ShieldCheck,
  SquareTerminal,
  Store,
  UserRound,
  Users,
  Waypoints,
} from "lucide-react";

import type { Capability, ConsoleCapabilities } from "../api/access";
import type { NavBadgeKey } from "../api/navBadges";

type NavTag = "new" | "beta";

export interface NavItem {
  to: string;
  label: string;
  icon: LucideIcon;
  /** Planned (Phase 3+) areas are shown, clearly labelled. */
  planned?: boolean;
  /**
   * The console capability (`GET /api/v1/me/capabilities`) the page needs.
   * Without it the item is hidden, and so is a group left without items;
   * the route shows "no access" instead of the page. No `cap`: always shown.
   */
  cap?: Capability | Capability[];
  /** Hides the item without closing the page: it opens from a link too. */
  menuCap?: Capability;
  /** The live counter shown next to the item (`useNavBadges`). */
  badge?: NavBadgeKey;
  /** A small static label, e.g. `new` for a recently added page. */
  tag?: NavTag;
  /** Left out of the command palette: an old path that only redirects to a listed page. */
  redirect?: true;
}

/** A collapsible group. Children are items or (one level deeper) sub-groups: group → sub-group → item. */
interface NavGroup {
  /** Stable id, used to remember the expanded state. */
  id: string;
  label: string;
  icon: LucideIcon;
  children: NavEntry[];
}

type NavEntry = NavItem | NavGroup;

/** A headed block of top-level entries (WORKLOADS, OPERATIONS, ...). No heading: shown first, unlabelled. */
export interface NavSection {
  id: string;
  heading?: string;
  entries: NavEntry[];
}

export const isGroup = (e: NavEntry): e is NavGroup => "children" in e;

/** Access Control pages: open to user admins and to access admins. */
const ACCESS_ADMIN: Capability[] = ["users_manage", "access_manage"];

/**
 * Fleet navigation, as in the console redesign (design/plans/mockups): flat
 * headed sections. Every route stays reachable; pages the mockups fold into
 * others (DNS, terminal, tunnels, plugins) keep an entry in the closest section.
 */
export const NAV_SECTIONS: NavSection[] = [
  {
    id: "home",
    entries: [
      { to: "/", label: "Overview", icon: LayoutDashboard },
      { to: "/apps", label: "Applications", icon: LayoutGrid, cap: ["projects_view", "infrastructure_view"] },
    ],
  },
  {
    id: "workloads",
    heading: "Workloads",
    entries: [
      { to: "/projects", label: "Projects", icon: Folder, cap: "projects_view", badge: "projects" },
      { to: "/services", label: "Services", icon: Box, cap: "services_view" },
      { to: "/templates", label: "Templates", icon: LayoutTemplate, cap: "package_install" },
    ],
  },
  {
    id: "infrastructure",
    heading: "Infrastructure",
    entries: [
      { to: "/clusters", label: "Clusters", icon: ServerCog, cap: "infrastructure_view" },
      { to: "/nodes", label: "Nodes", icon: Server, cap: "nodes_view", badge: "nodes" },
      { to: "/networks", label: "Networks", icon: Network, cap: "infrastructure_view" },
      { to: "/docker", label: "Docker", icon: Container, cap: "nodes_view" },
      { to: "/terminal", label: "Terminal", icon: SquareTerminal, cap: "terminal" },
    ],
  },
  {
    id: "traffic",
    heading: "Traffic",
    entries: [
      { to: "/ingress", label: "Ingress", icon: Globe, cap: "infrastructure_view" },
      { to: "/dns", label: "DNS", icon: Waypoints, cap: "infrastructure_view" },
    ],
  },
  {
    id: "observe",
    heading: "Observe",
    entries: [
      { to: "/logs", label: "Logs", icon: Logs, cap: "logs_view" },
      { to: "/alerts", label: "Alerts", icon: Bell, cap: "alerts_view", badge: "alerts" },
      { to: "/jobs", label: "Jobs", icon: Activity, cap: "jobs_view", badge: "jobs" },
      { to: "/audit", label: "Audit log", icon: ShieldCheck, cap: ["audit_view", "history_view"] },
    ],
  },
  {
    id: "admin",
    heading: "Admin",
    entries: [
      { to: "/team", label: "Team & access", icon: Users, cap: ACCESS_ADMIN },
      { to: "/secrets", label: "Secrets & registries", icon: KeyRound, cap: ["vault", "platform_settings"] },
      { to: "/approvals", label: "Approvals", icon: ClipboardCheck, menuCap: "approvals", badge: "approvals" },
      { to: "/admin/tunnels", label: "Tunnels & SFTP", icon: Cable, cap: ["tunnels", "sftp_access"] },
      { to: "/admin/updates", label: "Updates", icon: CircleArrowUp, cap: ["forge_updates", "software_updates"], badge: "forge" },
      { to: "/plugins", label: "Plugins", icon: PlugZap, cap: "plugins" },
      { to: "/settings", label: "Settings", icon: Settings, cap: ["platform_settings", "analytics_query"] },
    ],
  },
];

/** Every top-level entry, in order (helpers that do not care about headings). */
export const NAV: NavEntry[] = NAV_SECTIONS.flatMap((s) => s.entries);

/** Whether `item` is allowed; while `caps` is loading only ungated items are. */
export const allowed = (item: NavItem, caps: ConsoleCapabilities | undefined): boolean => capAllowed(item.cap, caps) && capAllowed(item.menuCap, caps);

/** Whether `caps` satisfy a gate: any of the listed capabilities. */
export const capAllowed = (cap: Capability | readonly Capability[] | undefined, caps: ConsoleCapabilities | undefined): boolean =>
  !cap || (typeof cap === "string" ? [cap] : cap).some((c) => caps?.[c] === true);

/** Applies item gates, drops groups left without children and turns a group with one child into that child. */
export function visibleNav(caps: ConsoleCapabilities | undefined, entries: NavEntry[] = NAV): NavEntry[] {
  const out: NavEntry[] = [];
  for (const e of entries) {
    if (isGroup(e)) {
      const children = visibleNav(caps, e.children);
      if (children.length === 1 && children[0]) out.push(children[0]);
      else if (children.length) out.push({ ...e, children });
    } else if (allowed(e, caps)) out.push(e);
  }
  return out;
}

/** The visible sections; a section without visible entries is dropped. */
export const visibleSections = (caps: ConsoleCapabilities | undefined): NavSection[] =>
  NAV_SECTIONS.map((s) => ({ ...s, entries: visibleNav(caps, s.entries) })).filter((s) => s.entries.length > 0);

/** `/logs` when Logs is the only page the user has besides the overview; the page to open after sign-in. */
export function landingPage(caps: ConsoleCapabilities | undefined): "/" | "/logs" {
  const pages = visibleNav(caps).filter((e) => isGroup(e) || (e.to !== "/" && !e.menuCap));
  const only = pages.length === 1 ? pages[0] : undefined;
  return only && !isGroup(only) && only.to === "/logs" ? "/logs" : "/";
}

/** The gate of the page at `path`: the gated item whose route is `path` or a parent of it (longest wins). */
export function gateOf(path: string): Capability | Capability[] | undefined {
  let best: NavItem | undefined;
  for (const i of ALL_ITEMS) {
    if (!i.cap || i.to === "/") continue;
    if ((path === i.to || path.startsWith(`${i.to}/`)) && (!best || i.to.length > best.to.length)) best = i;
  }
  return best?.cap;
}

/** Every item with the labels of the groups it sits in (for the palette and the header). */
function flatItems(entries: NavEntry[] = NAV, trail: string[] = []): (NavItem & { trail: string[] })[] {
  return entries.flatMap((e) => (isGroup(e) ? flatItems(e.children, [...trail, e.label]) : [{ ...e, trail }]));
}

/**
 * Pages reached from other pages (the project explorer, breadcrumbs), not
 * from the sidebar. Listed so they keep their capability gate and header title.
 */
const UNLISTED_ITEMS: NavItem[] = [
  { to: "/stacks", label: "Stacks", icon: Boxes, cap: "projects_view" },
  { to: "/app-store", label: "App Store", icon: Store, cap: "package_install" },
  { to: "/apps-installed", label: "Installed", icon: PackageCheck, cap: "nodes_view" },
  { to: "/apps-updates", label: "Package updates", icon: CircleArrowUp, cap: "software_updates" },
  { to: "/access", label: "Access control", icon: ShieldCheck, cap: ACCESS_ADMIN, redirect: true },
  { to: "/members", label: "Members", icon: Users, cap: "users_manage", redirect: true },
  { to: "/vault", label: "Credential vault", icon: KeyRound, cap: "vault", redirect: true },
  { to: "/sftp-access", label: "SFTP access", icon: FolderLock, cap: "sftp_access" },
  { to: "/profile", label: "Profile", icon: UserRound },
];

export const ALL_ITEMS: NavItem[] = [...flatItems(), ...UNLISTED_ITEMS];

/**
 * What the command palette lists under Pages: the sidebar plus the pages
 * reached only from other pages (so e.g. Package updates can be found), less
 * the old paths that just redirect.
 */
export function paletteItems(): (NavItem & { trail: string[] })[] {
  return [...flatItems(), ...UNLISTED_ITEMS.filter((i) => !i.redirect).map((i) => ({ ...i, trail: [] }))];
}
