import { useAllEnvironments, useServices } from "../../api/hooks";
import { useStacks } from "../../api/stacks";
import type { Service } from "../../api/types";
import { nsSlug } from "../../lib/nsSlug";

/**
 * What a Docker container belongs to in Forge, when anything:
 * - `app`: a Forge service (`forge-app-<environment>-<service>`, or the
 *   original name of an adopted container on its node), or a compose service
 *   registered from a stack (matched through its labels);
 * - `stack`: a compose stack Forge deployed.
 */
export type ContainerOwner =
  | { kind: "app"; id: string; name: string; app: Service; stackId?: string; stackName?: string }
  | { kind: "stack"; id: string; name: string; environmentId: string; service?: string }
  | undefined;

/** What the resolver needs to know about a stack. */
interface OwnerStack {
  id: string;
  name: string;
  environment_id: string;
}

const COMPOSE_PROJECT = "com.docker.compose.project";
const COMPOSE_SERVICE = "com.docker.compose.service";
/** Forge's label on every stack container: `<environment>/<stack>`. */
const FORGE_STACK = "forge.stack";

/** Whether the labels name this stack: Forge's label, or its compose project `forge-<environment>-<stack>`. */
function inStack(labels: Record<string, string>, stack: OwnerStack, environment: string | undefined): boolean {
  if (!environment) return false;
  const env = nsSlug(environment);
  const label = labels[FORGE_STACK];
  if (label) return label === `${env}/${stack.name}` || label === `${environment}/${stack.name}`;
  return labels[COMPOSE_PROJECT] === `forge-${env}-${stack.name}`;
}

/** Pure matcher; every input may be partial. `server` is the container's node: adopted names are only unique there. */
export function resolveOwner(
  server: string,
  name: string | undefined,
  labels: Record<string, string> | null | undefined,
  apps: Service[] | undefined,
  nsNameById: Record<string, string>,
  stacks: OwnerStack[] | undefined,
): ContainerOwner {
  const list = Array.isArray(apps) ? apps : [];
  const n = (name ?? "").replace(/^\//, "");
  if (n.startsWith("forge-app-")) {
    const hit = list.find((a) => {
      const ns = a.spec?.environment || nsNameById[a.environment_id] || "";
      const own = `forge-app-${ns}-${a.name}`;
      // A side-by-side rollout adds its slot: `--a` or `--b`.
      return ns && (n === own || n === `${own}--a` || n === `${own}--b`);
    });
    if (hit) return { kind: "app", id: hit.id, name: hit.name, app: hit };
  }
  const adopted = list.find((a) => a.runtime === "container" && a.adopted_from === n && a.instances?.some((i) => i.server_id === server));
  if (adopted) return { kind: "app", id: adopted.id, name: adopted.name, app: adopted };
  const stack = labels ? (stacks ?? []).find((s) => inStack(labels, s, nsNameById[s.environment_id])) : undefined;
  if (!stack) return undefined;
  const service = labels?.[COMPOSE_SERVICE];
  const svc = service ? list.find((a) => a.runtime === "compose-service" && a.spec?.service === service && a.spec?.stack_id === stack.id) : undefined;
  if (svc) return { kind: "app", id: svc.id, name: svc.name, app: svc, stackId: stack.id, stackName: stack.name };
  return { kind: "stack", id: stack.id, name: stack.name, environmentId: stack.environment_id, service };
}

function useOwnerData(enabled: boolean) {
  const apps = useServices(undefined, undefined, enabled);
  const environments = useAllEnvironments();
  const stacks = useStacks({}, enabled);
  const nsNameById: Record<string, string> = {};
  for (const ns of Array.isArray(environments.data) ? environments.data : []) nsNameById[ns.id] = ns.name;
  return { apps: apps.data, nsNameById, stacks: (stacks.data ?? []).map((e) => e.stack), ready: apps.isSuccess && environments.isSuccess && stacks.isSuccess };
}

/** Owner of one container. `ready` is false until every list has loaded, so "no owner" is only certain once it is true. */
export function useContainerOwner(server: string, name: string | undefined, labels: Record<string, string> | null | undefined, enabled = true): { owner: ContainerOwner; ready: boolean } {
  const d = useOwnerData(enabled);
  return { owner: resolveOwner(server, name, labels, d.apps, d.nsNameById, d.stacks), ready: d.ready };
}

/** Resolver for many rows at once (one set of queries). */
export function useOwnerResolver(enabled = true) {
  const d = useOwnerData(enabled);
  return (server: string, name: string | undefined, labels: Record<string, string> | null | undefined) => resolveOwner(server, name, labels, d.apps, d.nsNameById, d.stacks);
}
