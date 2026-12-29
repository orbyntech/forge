import { type EnvPath, serviceFullPath } from "../../api/envPaths";
import { type Server, type Service, nodeName } from "../../api/types";
import type { TreeGroup } from "../TreeMultiSelect";

/**
 * Project → environment → service → the nodes it runs on (one entry per
 * node; active before standby). Services of an unknown environment sit
 * under an "Other" header so they stay selectable.
 */
export function serviceTree(apps: Service[] | undefined, servers: Server[] | undefined, envOf: (id: string | null | undefined) => EnvPath | undefined): TreeGroup[] {
  const names = new Map((Array.isArray(servers) ? servers : []).map((s) => [s.id, nodeName(s)]));
  const NONE = "\uffff"; // sorts unknown projects and environments last
  return (Array.isArray(apps) ? apps : [])
    .map((a) => {
      const seen = new Set<string>();
      const children = (Array.isArray(a.instances) ? a.instances : [])
        .filter((i) => i?.server_id && !seen.has(i.server_id) && seen.add(i.server_id))
        .sort((x, y) => (x.role === y.role ? 0 : x.role === "active" ? -1 : 1))
        .map((i) => ({ id: i.server_id, label: names.get(i.server_id) ?? i.server_id.slice(0, 8), badge: i.role === "standby" ? "standby" : undefined }));
      const env = envOf(a.environment_id);
      const label = a.name || a.id.slice(0, 8);
      const path = [
        { id: env?.projectId ? `p:${env.projectId}` : "p:", label: env?.project ?? "Other" },
        { id: `e:${a.environment_id || "none"}`, label: env?.environment ?? (a.environment_id ? a.environment_id.slice(0, 8) : "No environment") },
      ];
      return { id: a.id, label, title: serviceFullPath(label, env), path, children, sort: [env?.project ?? NONE, env?.environment ?? NONE, label] };
    })
    .sort((x, y) => x.sort[0]!.localeCompare(y.sort[0]!) || x.path[0]!.id.localeCompare(y.path[0]!.id) || x.sort[1]!.localeCompare(y.sort[1]!) || x.path[1]!.id.localeCompare(y.path[1]!.id) || x.sort[2]!.localeCompare(y.sort[2]!))
    .map(({ sort: _sort, ...g }) => g);
}
