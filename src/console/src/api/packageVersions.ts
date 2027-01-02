// The versions that can be installed: of a package (read from each node's
// repositories, or from the registry of its image) and of any container
// image. Server: `src/forge/crates/apps/forge-server/src/api/package_versions.rs`.
import { useInfiniteQuery, useMutation, useQueryClient } from "@tanstack/react-query";

import { get, post } from "./client";
import { keys } from "./keys";

const enc = encodeURIComponent;
/** Enough for every version of most packages, so the recommended one is on the first page. */
const PAGE = 200;

/** One version of a package or tag of an image. Fields a source does not know keep their neutral value. */
export interface ListedVersion {
  version: string;
  /** The catalog channel it belongs to (`17`, `stable`); empty for images. */
  channel: string;
  /** The release line it is grouped under. */
  line: string;
  latest: boolean;
  recommended: boolean;
  lts: boolean;
  prerelease: boolean;
  end_of_life: boolean;
  /** `YYYY-MM-DD`. */
  eol: string | null;
  /** `YYYY-MM-DD`. */
  released_at: string | null;
  /** The nodes that offer it; empty for a package that is an image. */
  nodes: string[];
}

/** What every version list says about itself. */
interface VersionPage {
  checked_at: number | null;
  stale: boolean;
  error: string | null;
  total: number;
  versions: ListedVersion[];
}

/** What is known of one node's list. */
export interface NodeVersionState {
  server_id: string;
  checked_at: number | null;
  error: string | null;
  /** Why the package cannot be installed on this node at all. */
  unsupported: string | null;
  /** False when its agent is too old to install an exact version. */
  exact: boolean;
}

export interface PackageVersionList extends VersionPage {
  source: "node_repositories" | "registry";
  channels: string[];
  nodes: NodeVersionState[];
}

interface ImageVersionList extends VersionPage {
  /** The image without its tag. */
  image: string;
  tag: string | null;
  /** The flavours the image has; the empty one is the plain image. */
  variants: string[];
  /** The flavour listed. */
  variant: string;
}

type Raw = Record<string, unknown>;
const obj = (v: unknown): Raw => (v && typeof v === "object" ? (v as Raw) : {});
const list = (v: unknown): Raw[] => (Array.isArray(v) ? v.map(obj) : []);
const strings = (v: unknown): string[] => (Array.isArray(v) ? v.filter((x): x is string => typeof x === "string") : []);
const str = (v: unknown) => (typeof v === "string" ? v : "");
const text = (v: unknown) => (typeof v === "string" && v ? v : null);
const num = (v: unknown) => (typeof v === "number" && Number.isFinite(v) ? v : 0);

function normPage(r: Raw): VersionPage {
  const versions = list(r.versions).flatMap((v): ListedVersion[] =>
    str(v.version)
      ? [
          {
            version: str(v.version),
            channel: str(v.channel),
            line: str(v.line),
            latest: v.latest === true,
            recommended: v.recommended === true,
            lts: v.lts === true,
            prerelease: v.prerelease === true,
            end_of_life: v.end_of_life === true,
            eol: text(v.eol),
            released_at: text(v.released_at),
            nodes: strings(v.nodes),
          },
        ]
      : [],
  );
  return { checked_at: num(r.checked_at) || null, stale: r.stale === true, error: text(r.error), total: Math.max(num(r.total), versions.length), versions };
}

export function normPackageVersions(v: unknown): PackageVersionList {
  const r = obj(v);
  return {
    ...normPage(r),
    source: r.source === "registry" ? "registry" : "node_repositories",
    channels: strings(r.channels),
    nodes: list(r.nodes).map((n) => ({ server_id: str(n.server_id), checked_at: num(n.checked_at) || null, error: text(n.error), unsupported: text(n.unsupported), exact: n.exact !== false })),
  };
}

export function normImageVersions(v: unknown): ImageVersionList {
  const r = obj(v);
  return { ...normPage(r), image: str(r.image), tag: text(r.tag), variants: strings(r.variants), variant: str(r.variant) };
}

/** The offset of the page after `pages`, while the server has more. */
export function nextOffset(last: VersionPage, pages: VersionPage[]): number | undefined {
  const have = pages.reduce((n, p) => n + p.versions.length, 0);
  return last.versions.length > 0 && have < last.total ? have : undefined;
}

const packagePath = (id: string, nodes: readonly string[], q: string, prerelease: boolean, offset: number, limit: number) =>
  `/api/v1/packages/${enc(id)}/versions?${new URLSearchParams({ q, nodes: nodes.join(","), prerelease: String(prerelease), offset: String(offset), limit: String(limit) }).toString()}`;

/** The stored versions of a package on `nodes`, newest first; reading them again is {@link useRefreshPackageVersions}. */
export const usePackageVersions = (p: { id: string; nodes: readonly string[]; q?: string; prerelease?: boolean }, enabled = true) => {
  const nodes = [...p.nodes].sort();
  const q = p.q ?? "";
  const prerelease = p.prerelease ?? false;
  return useInfiniteQuery({
    queryKey: keys.packageVersionPage(p.id, nodes.join(","), q, prerelease),
    enabled,
    initialPageParam: 0,
    queryFn: ({ pageParam }) => get<unknown>(packagePath(p.id, nodes, q, prerelease, pageParam, PAGE)).then(normPackageVersions),
    getNextPageParam: (last, pages) => nextOffset(last, pages),
    // The last list stays while a search loads, but never that of another package.
    placeholderData: (prev, query) => (query?.queryKey[1] === p.id ? prev : undefined),
    staleTime: 30_000,
    retry: false,
  });
};

/** How many nodes answered between two reads of the list: a new time, or another error. */
export function answeredSince(before: readonly NodeVersionState[], now: readonly NodeVersionState[]): number {
  const old = new Map(before.map((n) => [n.server_id, n]));
  return now.filter((n) => {
    const o = old.get(n.server_id);
    return n.checked_at !== (o?.checked_at ?? null) || n.error !== (o?.error ?? null);
  }).length;
}

/** What a refresh did, in numbers of nodes (1 for a registry). */
interface RefreshResult {
  started: number;
  /** Read less than five minutes ago, so not read again. */
  fresh: number;
  /** Offline, or the agent is too old. */
  skipped: number;
  /** Asked, and not answered within the wait. */
  waiting: number;
}

const POLL_MS = 3000;
const WAIT_MS = 120_000;

/**
 * Reads a package's versions again. Nodes answer through a job, so this
 * stays pending and polls until each asked node answered or two minutes
 * passed; the lists on screen refresh as answers arrive.
 */
export const useRefreshPackageVersions = () => {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: async ({ id, nodes }: { id: string; nodes: readonly string[] }): Promise<RefreshResult> => {
      const read = () => get<unknown>(packagePath(id, nodes, "", false, 0, 1)).then(normPackageVersions);
      const show = () => qc.invalidateQueries({ queryKey: keys.packageVersions(id) });
      const before = await read();
      const r = obj(await post<unknown>(`/api/v1/packages/${enc(id)}/versions/refresh`, { server_ids: nodes }));
      const started = num(r.started);
      let answered = 0;

      // The server reads a registry before it answers; only nodes need waiting for.
      if (before.source === "registry") answered = started;
      const until = Date.now() + WAIT_MS;
      while (answered < started && Date.now() < until) {
        await new Promise((done) => setTimeout(done, POLL_MS));
        // A failed poll is only a missed look; the next one tries again.
        const now = await read().catch(() => null);
        const n = now ? answeredSince(before.nodes, now.nodes) : answered;
        if (n > answered) {
          answered = n;
          void show();
        }
      }
      await show();
      return { started, fresh: num(r.fresh), skipped: num(r.skipped), waiting: Math.max(0, started - answered) };
    },
  });
};

/** What a refresh has to say when it could not read everything; empty when it did. */
export function refreshNote(r: RefreshResult | undefined): string {
  if (!r) return "";
  const nodes = (n: number) => `${n} node${n === 1 ? "" : "s"}`;
  if (r.waiting) return `Still waiting for ${nodes(r.waiting)}; the list updates when they answer.`;
  if (r.skipped) return `Not read on ${nodes(r.skipped)}: offline, or the agent is too old to list versions.`;
  if (!r.started && r.fresh) return "Read less than 5 minutes ago; try again shortly.";
  return "";
}

interface ImageQuery {
  environment: string;
  image: string;
  q: string;
  /** Absent: the flavour of the image's current tag. */
  variant?: string;
  prerelease: boolean;
}

function imagePath(p: ImageQuery, offset: number, limit: number, refresh: boolean) {
  const params = new URLSearchParams({ image: p.image, q: p.q, prerelease: String(p.prerelease), refresh: String(refresh), offset: String(offset), limit: String(limit) });
  if (p.variant !== undefined) params.set("variant", p.variant);
  return `/api/v1/environments/${enc(p.environment)}/image-versions?${params.toString()}`;
}

/** The versions of a container image. The server asks the registry, so enable it only once somebody wants the list. */
export const useImageVersions = (p: ImageQuery, enabled: boolean) =>
  useInfiniteQuery({
    queryKey: keys.imageVersionPage(p.environment, p.image, p.q, p.variant, p.prerelease),
    enabled,
    initialPageParam: 0,
    queryFn: ({ pageParam }) => get<unknown>(imagePath(p, pageParam, PAGE, false)).then(normImageVersions),
    getNextPageParam: (last, pages) => nextOffset(last, pages),
    placeholderData: (prev, query) => (query?.queryKey[2] === p.image ? prev : undefined),
    staleTime: 60_000,
    retry: false,
  });

/** Has the server ask the registry again; it does so at most every five minutes. */
export const useRefreshImageVersions = () => {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (p: { environment: string; image: string }) => get<unknown>(imagePath({ ...p, q: "", prerelease: false }, 0, 1, true)),
    onSuccess: (_r, p) => qc.invalidateQueries({ queryKey: keys.imageVersions(p.environment) }),
  });
};
