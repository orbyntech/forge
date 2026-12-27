import { RouterProvider } from "@tanstack/react-router";
import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useMemo, useRef, useState } from "react";

import { fleetKeys, useAllEnvironments, useClusters, useProjects, useServers, useServices } from "../api/hooks";
import { ingressKeys, useSites } from "../api/ingress";
import { keys } from "../api/keys";
import { stackKeys, useStacks } from "../api/stacks";
import { nodeName } from "../api/types";
import { EMPTY_INDEX, type EntityIndex, type EntityKind, type NamedEntity, entityOf, hasNames, indexEntities, toIds, toNames } from "../lib/entityUrls";
import { router } from "./router";

/** What must be read again to name an entity of a kind: itself and what its slug starts with. */
const NEEDS: Readonly<Record<EntityKind, readonly EntityKind[]>> = {
  node: ["node"],
  cluster: ["cluster"],
  project: ["project"],
  site: ["site"],
  environment: ["environment", "project"],
  service: ["service", "environment", "project"],
  stack: ["stack", "environment", "project"],
};

/** The kind of the open page's entity while its name is not known yet (it was just created). */
function useUnnamed(index: EntityIndex): EntityKind | null {
  const [path, setPath] = useState("");
  useEffect(() => router.subscribe("onResolved", (e) => setPath(e.toLocation.pathname)), []);
  const open = entityOf(path);
  return open && !index.slugs.has(`${open.kind}:${open.id}`) ? open.kind : null;
}

/**
 * The names of everything the user may see. Each list is read once, then
 * followed in the cache as pages and live events refresh it, so this adds no
 * polling. A list that cannot be read counts as empty: its links keep ids.
 */
function useEntityIndex(): { index: EntityIndex; ready: boolean } {
  const cache = useQueryClient();
  const last = useRef<EntityIndex>(EMPTY_INDEX);
  const unnamed = useUnnamed(last.current);
  const read = (kind: EntityKind, key: readonly unknown[]) =>
    (cache.getQueryState(key)?.status ?? "pending") === "pending" || (unnamed !== null && NEEDS[unnamed].includes(kind));

  const nodes = useServers(read("node", keys.servers));
  const clusters = useClusters(read("cluster", keys.clusters));
  const projects = useProjects(read("project", fleetKeys.projects));
  const environments = useAllEnvironments(read("environment", fleetKeys.environments));
  const services = useServices(undefined, undefined, read("service", fleetKeys.serviceList(undefined, undefined)));
  const stacks = useStacks({}, read("stack", stackKeys.list(undefined, undefined)));
  const sites = useSites(read("site", ingressKeys.sites));

  const all: NamedEntity[] = [
    ...(nodes.data ?? []).map((n) => ({ kind: "node" as const, id: n.id, name: nodeName(n) })),
    ...(clusters.data ?? []).map((c) => ({ kind: "cluster" as const, id: c.id, name: c.name })),
    ...(projects.data ?? []).map((p) => ({ kind: "project" as const, id: p.id, name: p.name })),
    ...(environments.data ?? []).map((e) => ({ kind: "environment" as const, id: e.id, name: e.name, within: e.project_id })),
    ...(services.data ?? []).map((s) => ({ kind: "service" as const, id: s.id, name: s.name, within: s.environment_id })),
    ...(stacks.data ?? []).map((s) => ({ kind: "stack" as const, id: s.stack.id, name: s.stack.name, within: s.stack.environment_id })),
    ...(sites.data ?? []).map((s) => ({ kind: "site" as const, id: s.id, name: s.name })),
  ];
  // Lists refresh often and names rarely change: keep the index while they don't.
  const names = JSON.stringify(all.map((e) => [e.kind, e.id, e.name, e.within]));
  const index = useMemo(() => indexEntities(all, last.current), [names]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => {
    last.current = index;
  }, [index]);

  return { index, ready: ![nodes, clusters, projects, environments, services, stacks, sites].some((q) => q.isPending) };
}

/** The router, with names instead of ids in the address bar and in every link. */
export function NamedRouter() {
  const { index, ready } = useEntityIndex();
  // An address with names can only be read once the names are known.
  const [waiting, setWaiting] = useState(() => hasNames(new URL(location.href)));
  if (waiting && ready) setWaiting(false);

  const rewrite = useMemo(
    () => ({ input: ({ url }: { url: URL }) => toIds(url, index), output: ({ url }: { url: URL }) => toNames(url, index) }),
    [index],
  );

  // The page that is open gets its name as soon as it is known.
  useEffect(() => {
    if (waiting) return;
    const at = router.history.location;
    const here = new URL(at.href, location.origin);
    const named = toNames(toIds(here, index) ?? here, index);
    const href = named ? named.pathname + named.search + named.hash : at.href;
    if (href !== at.href) router.history.replace(href, at.state, { ignoreBlocker: true });
  }, [index, waiting]);

  const view = useMemo(() => <RouterProvider router={router} rewrite={rewrite} />, [rewrite]);
  return waiting ? <div className="grid h-screen place-items-center text-muted">Loading…</div> : view;
}
