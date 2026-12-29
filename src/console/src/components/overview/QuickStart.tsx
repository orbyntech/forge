// The five usual ways to begin, as tiles.
import { Link } from "@tanstack/react-router";
import { Container, FolderKanban, Network, Rocket, Server, Zap } from "lucide-react";

import { Card } from "../ui/forge";

const START = [
  { to: "/services/new", label: "Deploy a service", icon: Rocket, tone: "accent" },
  { to: "/templates", label: "Use a template", icon: Container, tone: "teal" },
  { to: "/projects/new", label: "New project", icon: FolderKanban, tone: "violet" },
  { to: "/nodes/add", label: "Add a node", icon: Server, tone: "ok" },
  { to: "/clusters/new", label: "New cluster", icon: Network, tone: "orange" },
] as const;

export function QuickStart() {
  return (
    <Card title="Quick start" icon={<Zap className="i" />}>
      <div className="ov-start">
        {START.map(({ to, label, icon: Icon, tone }) => (
          <Link key={to} to={to} style={{ ["--c" as string]: `var(--color-${tone})` }}>
            <Icon aria-hidden />
            {label}
          </Link>
        ))}
      </div>
    </Card>
  );
}
