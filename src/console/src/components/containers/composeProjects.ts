import type { ContainerSummary } from "../../api/hooks";

/** Docker Compose's own labels on every container it creates. */
export const COMPOSE_PROJECT = "com.docker.compose.project";
const COMPOSE_SERVICE = "com.docker.compose.service";
const COMPOSE_DIR = "com.docker.compose.project.working_dir";
const COMPOSE_FILES = "com.docker.compose.project.config_files";
/** Forge's stack label; those stacks are listed from Forge's own records. */
const FORGE_STACK = "forge.stack";

/** A compose project found on a node by its containers' labels. */
export interface ComposeProject {
  name: string;
  workingDir?: string;
  configFiles?: string;
  services: string[];
  containers: ContainerSummary[];
  running: number;
}

/** The compose project a container belongs to, if any. */
export const composeProjectOf = (c: ContainerSummary): string | undefined => c.labels?.[COMPOSE_PROJECT] || undefined;

/** Groups the containers Compose started outside Forge by project, sorted by name. */
export function groupComposeProjects(rows: ContainerSummary[]): ComposeProject[] {
  const byName = new Map<string, ComposeProject>();

  for (const c of rows) {
    const name = composeProjectOf(c);
    if (!name || c.labels?.[FORGE_STACK]) continue;

    let p = byName.get(name);
    if (!p) {
      p = {
        name,
        workingDir: c.labels?.[COMPOSE_DIR],
        configFiles: c.labels?.[COMPOSE_FILES],
        services: [],
        containers: [],
        running: 0,
      };
      byName.set(name, p);
    }

    const service = c.labels?.[COMPOSE_SERVICE];
    if (service && !p.services.includes(service)) p.services.push(service);
    p.containers.push(c);
    if (c.state === "running") p.running += 1;
  }

  return [...byName.values()].sort((a, b) => a.name.localeCompare(b.name));
}
