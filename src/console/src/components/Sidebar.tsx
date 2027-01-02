import { Link, useRouterState } from "@tanstack/react-router";
import { X } from "lucide-react";
import { useState } from "react";

import { useMyCapabilities } from "../api/access";
import { useBranding } from "../api/branding";
import { useNavBadges, type NavBadge } from "../api/navBadges";
import { isGroup, type NavItem, visibleSections } from "../app/nav";
import { BrandLogo } from "./branding/BrandLogo";
import { PinnedNav } from "./Pins";

/** The live counter beside a nav item: a number, red when it needs attention. */
function Count({ c }: { c?: NavBadge }) {
  if (!c || c.n <= 0) return null;
  return (
    <span className={`n ${c.tone === "bad" ? "bad" : ""}`} title={c.title}>
      {c.total ? `${c.n}/${c.total}` : c.n}
    </span>
  );
}

/** Whether `to` is the page at `path` (Overview and Clusters match only exactly). */
export const navActive = (path: string, to: string) => (to === "/" ? path === "/" : path === to || path.startsWith(`${to}/`));

/**
 * Main navigation (redesign `aside.side`): brand, the pinned list, then flat
 * headed sections. On phones it slides in over the page (`.nav-open` on the
 * shell) and closes when a link is followed.
 */
export function Sidebar({ onClose }: { onClose: () => void }) {
  const path = useRouterState({ select: (s) => s.location.pathname });
  const caps = useMyCapabilities().data;
  const badges = useNavBadges();
  const branding = useBranding();
  // A request can arrive before the capabilities are asked for again.
  const sections = visibleSections(caps && badges.approvals ? { ...caps, approvals: true } : caps);
  const [pinsOpen, setPinsOpen] = useState<Set<string>>(() => new Set(["pins"]));
  const setGroup = (id: string, v: boolean) =>
    setPinsOpen((s) => {
      const n = new Set(s);
      if (v) n.add(id);
      else n.delete(id);
      return n;
    });
  const item = (it: NavItem) => (
    <Link key={it.to} to={it.to} className={navActive(path, it.to) ? "on" : ""} onClick={onClose}>
      <it.icon className="i" aria-hidden />
      <span>{it.label}</span>
      <Count c={it.badge ? badges[it.badge] : undefined} />
    </Link>
  );

  return (
    <aside className="side" aria-label="Main">
      <div className="brand">
        <BrandLogo />
        <div className="min-w-0 break-words">
          {branding.app_name}
          <small>{branding.tagline}</small>
        </div>
        <button type="button" className="iconbtn only-phone" onClick={onClose} aria-label="Close menu">
          <X className="i" />
        </button>
      </div>
      <nav className="nav">
        <div className="side-pins">
          <PinnedNav open={pinsOpen} setGroup={setGroup} isActive={(to) => navActive(path, to)} />
        </div>
        {sections.map((sec) => (
          <div key={sec.id} role="group" aria-label={sec.heading ?? "Main"}>
            {sec.heading && <div className="grp">{sec.heading}</div>}
            {sec.entries.flatMap((e) => (isGroup(e) ? e.children.filter((c) => !isGroup(c)).map((c) => item(c as NavItem)) : [item(e)]))}
          </div>
        ))}
      </nav>
    </aside>
  );
}
