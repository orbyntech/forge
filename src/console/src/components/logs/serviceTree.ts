import { type EnvPath, serviceFullPath } from "../../api/envPaths";
import { type Server, type Service, nodeName } from "../../api/types";
import { shortId } from "../../lib/shortId";
import type { TreeGroup, TreeSection } from "../TreeMultiSelect";

type EnvOf = (id: string | null | undefined) => EnvPath | undefined;

const list = <T,>(v: T[] | undefined): T[] => (Array.isArray(v) ? v : []);

/** Project names inside one workspace, where they are unique. */
const nameKey = (a: Service, project: string) => `${a.workspace_id}/${project}`;

/**
 * Project → environment → service → the nodes it runs on (one entry per
 * node; active before standby). An environment nobody gave a name for shows
 * the end of its id, with the whole id in the tooltip. Services without a
 * known project sit under an "Other" header so they stay selectable.
 */
export function serviceTree(apps: Service[] | undefined, servers: Server[] | undefined, envOf: EnvOf): TreeGroup[] {
  const names = new Map(list(servers).map((s) => [s.id, nodeName(s)]));
  const NONE = "\uffff"; // sorts unknown projects and environments last

  // A project may be known by id for one service and only by name for the
  // next: both belong under one header.
  const idByName = new Map<string, string>();
  for (const a of list(apps)) {
    const env = envOf(a.environment_id);
    if (env?.projectId && env.project) idByName.set(nameKey(a, env.project), env.projectId);
  }

  const projectOf = (a: Service, env: EnvPath | undefined): TreeSection => {
    if (!env?.project) return { id: env?.projectId ? `p:${env.projectId}` : "p:", label: "Other" };
    const id = env.projectId ?? idByName.get(nameKey(a, env.project));
    return { id: id ? `p:${id}` : `n:${nameKey(a, env.project)}`, label: env.project };
  };

  return list(apps)
    .map((a) => {
      const seen = new Set<string>();
      const children = list(a.instances)
        .filter((i) => i?.server_id && !seen.has(i.server_id) && seen.add(i.server_id))
        .sort((x, y) => (x.role === y.role ? 0 : x.role === "active" ? -1 : 1))
        .map((i) => ({ id: i.server_id, label: names.get(i.server_id) ?? shortId(i.server_id), badge: i.role === "standby" ? "standby" : undefined }));
      const env = envOf(a.environment_id);
      const label = a.name || shortId(a.id);
      const envLabel = env?.environment ?? (a.environment_id ? shortId(a.environment_id) : "No environment");
      const path: TreeSection[] = [
        projectOf(a, env),
        { id: `e:${a.environment_id || "none"}`, label: envLabel, title: env ? undefined : a.environment_id || undefined },
      ];
      return {
        id: a.id,
        label,
        title: env ? serviceFullPath(label, env) : a.environment_id ? `${envLabel}/${label}` : label,
        path,
        children,
        sort: [env?.project ?? NONE, env?.environment ?? NONE, label],
      };
    })
    .sort((x, y) => x.sort[0]!.localeCompare(y.sort[0]!) || x.path[0]!.id.localeCompare(y.path[0]!.id) || x.sort[1]!.localeCompare(y.sort[1]!) || x.path[1]!.id.localeCompare(y.path[1]!.id) || x.sort[2]!.localeCompare(y.sort[2]!))
    .map(({ sort: _sort, ...g }) => g);
}
