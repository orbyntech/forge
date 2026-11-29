// Where an environment sits: its project and its own name. Service names are
// unique only inside an environment, and environment names repeat across
// projects, so lists that mix services from several environments show
// `project/environment` next to each name.

import { useCallback, useMemo } from "react";

import { useAllEnvironments, useProjects } from "./hooks";

/** An environment with its project; the project is `null` when unassigned or not visible. */
export interface EnvPath {
  environmentId: string;
  environment: string;
  projectId: string | null;
  project: string | null;
  /** `project/environment`, or just the environment name without a project. */
  path: string;
}

const arr = <T,>(v: T[] | undefined | null): T[] => (Array.isArray(v) ? v : []);

/** `api · workpilot/test`; the bare name when the environment is unknown. */
export const serviceWithContext = (name: string, p: EnvPath | undefined): string => (p ? `${name} · ${p.path}` : name);

/** `workpilot/test/api`, for tooltips and search; the bare name when the environment is unknown. */
export const serviceFullPath = (name: string, p: EnvPath | undefined): string => (p ? `${p.path}/${name}` : name);

/**
 * Environment id → project and environment names, from the shared project
 * and environment queries. Either query failing (or an older server) only
 * drops the context it would have supplied; `of` then returns `undefined`.
 */
export function useEnvPaths() {
  const projects = useProjects();
  const environments = useAllEnvironments();
  const map = useMemo(() => {
    const out = new Map<string, EnvPath>();
    const projectName = new Map<string, string>();
    for (const p of arr(projects.data)) {
      if (!p?.id) continue;
      projectName.set(p.id, p.name);
      for (const e of arr(p.environments)) {
        if (e?.id) out.set(e.id, { environmentId: e.id, environment: e.name, projectId: p.id, project: p.name, path: `${p.name}/${e.name}` });
      }
    }

    // Environments the project list does not carry (unassigned ones).
    for (const e of arr(environments.data)) {
      if (!e?.id || out.has(e.id)) continue;
      const project = e.project_id ? (projectName.get(e.project_id) ?? null) : null;
      out.set(e.id, { environmentId: e.id, environment: e.name, projectId: e.project_id, project, path: project ? `${project}/${e.name}` : e.name });
    }
    return out;
  }, [projects.data, environments.data]);
  // Stable while the data is, so callers can memoize on it.
  const of = useCallback((envId: string | null | undefined): EnvPath | undefined => (envId ? map.get(envId) : undefined), [map]);
  return {
    of,
    isPending: projects.isPending && environments.isPending,
  };
}
