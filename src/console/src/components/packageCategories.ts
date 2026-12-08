// App Store package categories: label and icon of each.
import { Activity, Box, Boxes, Code2, Database, GitBranch, Globe, HardDrive, MessagesSquare, Network, Wrench, type LucideIcon } from "lucide-react";

import type { PackageCategory } from "../api/types";

export const CATEGORIES: { id: PackageCategory; label: string; icon: LucideIcon }[] = [
  { id: "runtimes", label: "Runtimes", icon: Code2 },
  { id: "web", label: "Web servers", icon: Globe },
  { id: "databases", label: "Databases", icon: Database },
  { id: "storage", label: "Object storage", icon: HardDrive },
  { id: "containers", label: "Containers", icon: Boxes },
  { id: "messaging", label: "Messaging", icon: MessagesSquare },
  { id: "monitoring", label: "Monitoring", icon: Activity },
  { id: "devops", label: "DevOps", icon: GitBranch },
  { id: "dns", label: "DNS", icon: Network },
  { id: "tools", label: "Tools", icon: Wrench },
];
export const categoryIcon = (c: PackageCategory) => CATEGORIES.find((x) => x.id === c)?.icon ?? Box;
