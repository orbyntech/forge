import { ArrowUpCircle, Bell, Boxes, CircleDot, Container, Globe, HeartPulse, Network, Package, Rocket, Server, ShieldCheck, SlidersHorizontal, Tag, type LucideIcon } from "lucide-react";

import type { EventCategory } from "../../api/types";

/** Icon and tint of each event category. */
export const CATEGORY_ICON: Record<EventCategory, { icon: LucideIcon; cls: string }> = {
  deploy: { icon: Rocket, cls: "bg-pink-soft text-pink" },
  service: { icon: Boxes, cls: "bg-indigo-soft text-indigo" },
  site: { icon: Globe, cls: "bg-teal-soft text-teal" },
  package: { icon: Package, cls: "bg-violet-soft text-violet" },
  container: { icon: Container, cls: "bg-indigo-soft text-indigo" },
  health: { icon: HeartPulse, cls: "bg-ok-soft text-ok" },
  alert: { icon: Bell, cls: "bg-orange-soft text-orange" },
  certificate: { icon: ShieldCheck, cls: "bg-teal-soft text-teal" },
  config: { icon: SlidersHorizontal, cls: "bg-panel-2 text-muted" },
  release: { icon: Tag, cls: "bg-pink-soft text-pink" },
  update: { icon: ArrowUpCircle, cls: "bg-accent-soft text-accent" },
  node: { icon: Server, cls: "bg-accent-soft text-accent" },
  network: { icon: Network, cls: "bg-sky-soft text-sky" },
  other: { icon: CircleDot, cls: "bg-panel-2 text-muted" },
};
