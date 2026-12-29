// Where an environment sits: its project and its own name. Service names are
// unique only inside an environment, and environment names repeat across
// projects, so lists that mix services from several environments show
// `project/environment` next to each name.

import { useCallback, useMemo } from "react";

import { useAllEnvironments, useProjects, useServices } from "./hooks";
import type { Environment, Project, Service } from "./types";

/** An environment with its project; the project is `null` when unassigned or not known. */
export interface EnvPath {
  environmentId: string;
  environment: string;
  /** `null` when unassigned, or when only its name is known because the caller may not open it. */
  projectId: string | null;
  project: string | null;
  /** `project/environment`, or just the environment name without a project. */
  path: string;
}

const arr = <T,>(v: T[] | undefined | null): T[] => (Array.isArray(v) ? v : []);

/** `api · shop/test`; the bare name when the environment is unknown. */
export const serviceWithContext = (name: string, p: EnvPath | undefined): string => (p ? `${name} · ${p.path}` : name);

/** `shop/test/api`, for tooltips and search; the bare name when the environment is unknown. */
export const serviceFullPath = (name: string, p: EnvPath | undefined): string => (p ? `${p.path}/${name}` : name);

type Place = Pick<Service, "environment_id" | "environment_name" | "project_name">;

const pathTo = (project: string | null, environment: string) => (project ? `${project}/${environment}` : environment);

/**
 * Environment id → project and environment names. The lists hold what the
 * caller may open; a service also carries the names of its own place, so an
 * account that may view a single service still sees where it sits. A place
 * known only by those names has no `projectId`, so nothing links to it.
 */
export function envPathMap(projects: Project[] | undefined, environments: Environment[] | undefined, services: Place[] | undefined): Map<string, EnvPath> {
  const out = new Map<string, EnvPath>();
  const projectName = new Map<string, string>();
  for (const p of arr(projects)) {
    if (!p?.id) continue;
    projectName.set(p.id, p.name);
    for (const e of arr(p.environments)) {
      if (e?.id) out.set(e.id, { environmentId: e.id, environment: e.name, projectId: p.id, project: p.name, path: pathTo(p.name, e.name) });
    }
  }

  // Environments the project list does not carry (unassigned ones, or of a project the caller may not view).
  for (const e of arr(environments)) {
    if (!e?.id || out.has(e.id)) continue;
    const project = e.project_id ? (projectName.get(e.project_id) ?? null) : null;
    out.set(e.id, { environmentId: e.id, environment: e.name, projectId: e.project_id, project, path: pathTo(project, e.name) });
  }

  // Whatever is still missing comes from the services themselves.
  for (const s of arr(services)) {
    if (!s?.environment_id) continue;
    const known = out.get(s.environment_id);
    const environment = known?.environment || s.environment_name;
    if (!environment || known?.project || (known && !s.project_name)) continue;
    const project = s.project_name || null;
    out.set(s.environment_id, { environmentId: s.environment_id, environment, projectId: known?.projectId ?? null, project, path: pathTo(project, environment) });
  }
  return out;
}

/**
 * Where environments sit, from the shared project, environment and service
 * queries. One failing (or an older server) only drops the names it would
 * have supplied; `of` then returns `undefined`.
 */
export function useEnvPaths() {
  const projects = useProjects();
  const environments = useAllEnvironments();
  const services = useServices();
  const map = useMemo(() => envPathMap(projects.data, environments.data, services.data), [projects.data, environments.data, services.data]);
  // Stable while the data is, so callers can memoize on it.
  const of = useCallback((envId: string | null | undefined): EnvPath | undefined => (envId ? map.get(envId) : undefined), [map]);
  return {
    of,
    isPending: projects.isPending && environments.isPending,
  };
}
