// Names instead of ids in the address bar. Pages and links keep working with
// ids; the router turns `/nodes/<id>` into `/nodes/lab-a` when it writes an
// address and back when it reads one (`app/entityNames.ts`). An address with
// an id always works, and an id without a known name stays an id. Pure.

export type EntityKind = "node" | "cluster" | "project" | "environment" | "service" | "stack" | "site";

/** One entity as the lists give it. `within`: the environment of a service or stack, the project of an environment. */
export interface NamedEntity {
  kind: EntityKind;
  id: string;
  name: string;
  within?: string | null;
}

export interface EntityIndex {
  /** `<kind>:<id>` → slug. */
  slugs: ReadonlyMap<string, string>;
  /** `<kind>:<slug>` → id. */
  ids: ReadonlyMap<string, string>;
}

export const EMPTY_INDEX: EntityIndex = { slugs: new Map(), ids: new Map() };

const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;
const isId = (s: string) => UUID.test(s);

/** Words that mean something else where a slug would stand: pages, and filter values. */
const RESERVED = new Set(["new", "new-container", "add", "endpoints", "none", "all", "env", "unassigned"]);

/** A name as it stands in an address: lowercase letters, digits, `-`, `.` and `_`. `""` when nothing is left. */
export function slugOf(name: string): string {
  const s = name
    .normalize("NFC")
    .toLowerCase()
    .replace(/[^\p{L}\p{M}\p{N}._]+/gu, "-")
    .replace(/^[-.]+|[-.]+$/g, "");
  return RESERVED.has(s) || isId(s) ? "" : s;
}

/**
 * The slugs of everything in `all`. Two entities can share a slug (two nodes
 * with one hostname): the oldest keeps the plain one (ids sort by creation),
 * the others get the end of their id. Slugs of `before` that nothing uses
 * any more still lead to their entity, so a rename does not break the page
 * that is open.
 */
export function indexEntities(all: readonly NamedEntity[], before: EntityIndex = EMPTY_INDEX): EntityIndex {
  const slugs = new Map<string, string>();
  const ids = new Map<string, string>();
  const add = (e: NamedEntity, parent: string) => {
    const own = slugOf(e.name);
    if (!own) return;
    const plain = `${parent}${own}`;
    const slug = ids.has(`${e.kind}:${plain}`) ? `${plain}-${e.id.slice(-6)}` : plain;
    slugs.set(`${e.kind}:${e.id}`, slug);
    ids.set(`${e.kind}:${slug}`, e.id);
  };
  const sorted = [...all].sort((a, b) => (a.id < b.id ? -1 : a.id > b.id ? 1 : 0));
  const inside = (kinds: readonly EntityKind[], parentKind: EntityKind) => {
    for (const e of sorted) {
      const parent = kinds.includes(e.kind) && e.within ? slugs.get(`${parentKind}:${e.within}`) : undefined;
      if (parent) add(e, `${parent}/`);
    }
  };

  for (const e of sorted) if (e.kind === "node" || e.kind === "cluster" || e.kind === "project" || e.kind === "site") add(e, "");
  inside(["environment"], "project");
  inside(["service", "stack"], "environment");
  for (const [slug, id] of before.ids) if (!ids.has(slug)) ids.set(slug, id);
  return { slugs, ids };
}

/** First path segment(s) → what follows them. */
const PATHS: readonly { base: string; kind: EntityKind; parts: number }[] = [
  { base: "/nodes/", kind: "node", parts: 1 },
  { base: "/clusters/", kind: "cluster", parts: 1 },
  { base: "/projects/", kind: "project", parts: 1 },
  { base: "/ingress/endpoints/", kind: "site", parts: 1 },
  { base: "/services/", kind: "service", parts: 3 },
  { base: "/stacks/", kind: "stack", parts: 3 },
];

/** Query keys that hold ids, alone or separated by commas. */
const QUERY: Readonly<Record<string, EntityKind>> = {
  cluster: "cluster",
  project: "project",
  env: "environment",
  environment: "environment",
  ns: "environment",
  node: "node",
  nodes: "node",
  service: "service",
  services: "service",
  stack: "stack",
};

/** Pages whose query belongs to a protocol or another window: left alone. */
const PLAIN = /^\/(popout|connect|device|step-up|reset-password)(\/|$)/;

const decode = (s: string) => {
  try {
    return decodeURIComponent(s);
  } catch {
    return s;
  }
};
const encodePath = (slug: string) => slug.split("/").map(encodeURIComponent).join("/");

/** Replaces the values of id-holding query keys; `null` when nothing changed. */
function mapQuery(search: string, map: (kind: EntityKind, value: string) => string | undefined): string | null {
  if (!search) return null;
  let changed = false;
  const out = search
    .slice(1)
    .split("&")
    .map((pair) => {
      const eq = pair.indexOf("=");
      const kind = eq > 0 ? QUERY[pair.slice(0, eq)] : undefined;
      if (!kind) return pair;
      const values = decode(pair.slice(eq + 1).replace(/\+/g, " ")).split(",");
      const mapped = values.map((v) => map(kind, v) ?? v);
      if (mapped.every((v, i) => v === values[i])) return pair;
      changed = true;
      return `${pair.slice(0, eq)}=${mapped.map(encodePath).join(",")}`;
    });
  return changed ? `?${out.join("&")}` : null;
}

function rewritten(url: URL, path: string | null, search: string | null): URL | undefined {
  if (path === null && search === null) return undefined;
  const next = new URL(url);
  if (path !== null) next.pathname = path;
  if (search !== null) next.search = search;
  return next;
}

/** The address to show for one with ids; `undefined` when it stays as it is. */
export function toNames(url: URL, index: EntityIndex): URL | undefined {
  if (PLAIN.test(url.pathname)) return undefined;
  let path: string | null = null;
  const at = PATHS.find((p) => url.pathname.startsWith(p.base));

  if (at) {
    const [id = "", ...rest] = url.pathname.slice(at.base.length).split("/");
    const slug = index.slugs.get(`${at.kind}:${id}`);
    if (slug) {
      // An environment's own slug starts with its project.
      const env = at.kind === "project" && rest[0] === "env" ? index.slugs.get(`environment:${rest[1] ?? ""}`) : undefined;
      if (env?.startsWith(`${slug}/`)) rest[1] = encodePath(env.slice(slug.length + 1));
      path = [at.base + encodePath(slug), ...rest].join("/");
    }
  }

  return rewritten(url, path, mapQuery(url.search, (kind, v) => index.slugs.get(`${kind}:${v}`)));
}

/** The address with ids for one with names; `undefined` when there is nothing to replace. */
export function toIds(url: URL, index: EntityIndex): URL | undefined {
  if (PLAIN.test(url.pathname)) return undefined;
  let path: string | null = null;
  const at = PATHS.find((p) => url.pathname.startsWith(p.base));

  if (at) {
    const segments = url.pathname.slice(at.base.length).split("/");
    const slug = segments.slice(0, at.parts).map(decode).join("/");
    const id = index.ids.get(`${at.kind}:${slug}`);
    if (id) {
      const rest = segments.slice(at.parts);
      if (at.kind === "project" && rest[0] === "env" && rest[1]) rest[1] = index.ids.get(`environment:${slug}/${decode(rest[1])}`) ?? rest[1];
      path = [at.base + id, ...rest].join("/");
    }
  }

  return rewritten(url, path, mapQuery(url.search, (kind, v) => index.ids.get(`${kind}:${v}`)));
}

/** Whether a path that was read with `toIds` still has a name: nothing the user may see is called that. */
export function isUnknownName(pathname: string): boolean {
  const at = PATHS.find((p) => pathname.startsWith(p.base));
  const first = at ? decode(pathname.slice(at.base.length).split("/")[0] ?? "") : "";
  return first !== "" && !isId(first) && !RESERVED.has(first);
}

/** Whether `url` names an entity, so the names must be known before a page can open. */
export function hasNames(url: URL): boolean {
  if (PLAIN.test(url.pathname)) return false;
  if (isUnknownName(url.pathname)) return true;
  let named = false;
  mapQuery(url.search, (_, v) => {
    if (v && !isId(v) && !RESERVED.has(v)) named = true;
    return undefined;
  });
  return named;
}

/** The entity a path with ids opens, whether or not its name is known. */
export function entityOf(pathname: string): { kind: EntityKind; id: string } | null {
  const env = /^\/projects\/[^/]+\/env\/([^/]+)/.exec(pathname);
  if (env?.[1]) return isId(env[1]) ? { kind: "environment", id: env[1] } : null;
  const at = PATHS.find((p) => pathname.startsWith(p.base));
  const id = at ? (pathname.slice(at.base.length).split("/")[0] ?? "") : "";
  return at && isId(id) ? { kind: at.kind, id } : null;
}
