import type { PublishedPort } from "../../../../api/types";
import { domainHref, siteTargets, type Site } from "../../../../api/ingress";

/** One published (or internal) port of a container. */
export interface Port {
  host?: number;
  target: number;
  proto: string;
  /** Ports in a collapsed range (`host…host+span-1 → target…target+span-1`); 1 for a single port. */
  span: number;
  /** The address the port is bound to when not every address (`127.0.0.1`, `::1`, a specific IP). */
  ip?: string;
}

/** Wildcard bindings (every address) are the node's address; anything else is shown as bound. */
export const WILDCARDS = new Set(["", "0.0.0.0", "::", "[::]"]);

export const isLoopback = (ip: string | undefined) =>
  !!ip && (ip.startsWith("127.") || ip === "::1" || ip === "[::1]");

/** Collapses consecutive mappings (same proto, both offsets +1) into range entries. */
export function collapse(ports: Port[]): Port[] {
  const out: Port[] = [];
  for (const p of ports) {
    const last = out[out.length - 1];
    if (
      last &&
      last.proto === p.proto &&
      last.ip === p.ip &&
      !!last.host === !!p.host &&
      p.target === last.target + last.span &&
      (!p.host || p.host === (last.host ?? 0) + last.span)
    )
      last.span += 1;
    else out.push({ ...p });
  }
  return out;
}

export const range = (from: number, span: number) =>
  span > 1 ? `${from}-${from + span - 1}` : `${from}`;

/** Parses the agent's `ip:public->private/proto` or `private/proto` list entries; duplicates (IPv4/IPv6) collapse. */
export function parsePorts(list: string[] | undefined): Port[] {
  const out = new Map<string, Port>();
  for (const s of Array.isArray(list) ? list : []) {
    const m =
      /^(.*):(\d+)->(\d+)\/(\w+)$/.exec(s) ?? /^()()(\d+)\/(\w+)$/.exec(s);
    if (!m) continue;
    const ip = WILDCARDS.has(m[1] ?? "") ? undefined : m[1];
    const p: Port = {
      host: m[2] ? Number(m[2]) : undefined,
      target: Number(m[3]),
      proto: m[4] ?? "tcp",
      span: 1,
      ...(ip ? { ip } : {}),
    };
    out.set(`${p.ip ?? ""}|${p.host ?? ""}:${p.target}/${p.proto}`, p);
  }
  return collapse(
    [...out.values()].sort(
      (a, b) =>
        a.proto.localeCompare(b.proto) ||
        (a.ip ?? "").localeCompare(b.ip ?? "") ||
        (a.host ?? 1e9) - (b.host ?? 1e9) ||
        a.target - b.target,
    ),
  );
}

export const fromPublished = (ps: PublishedPort[] | undefined): Port[] =>
  collapse(
    (Array.isArray(ps) ? ps : [])
      .filter((p) => p && typeof p.target === "number")
      .map((p) => ({
        host: p.port || undefined,
        target: p.target,
        proto: p.proto || "tcp",
        span: 1,
      }))
      .sort(
        (a, b) =>
          a.proto.localeCompare(b.proto) ||
          (a.host ?? 1e9) - (b.host ?? 1e9) ||
          a.target - b.target,
      ),
  );

export const inRange = (x: number, from: number, span: number) =>
  x >= from && x < from + span;

/** Endpoint domains that route to this service on `port` (container or published), with their scheme. */
export function domainsFor(
  sites: Site[],
  serviceId: string,
  p: Port,
): { url?: string; name: string }[] {
  const out: { url?: string; name: string }[] = [];
  for (const s of sites) {
    if (
      !siteTargets(s).some(
        (t) =>
          t.kind === "app" &&
          t.service_id === serviceId &&
          (inRange(t.port, p.target, p.span) ||
            (!!p.host && inRange(t.port, p.host, p.span))),
      )
    )
      continue;
    const scheme =
      s.config?.spec?.tls && s.config.spec.tls !== "off" ? "https" : "http";
    for (const d of Array.isArray(s.config?.spec?.domains)
      ? s.config.spec.domains
      : [])
      if (d) out.push({ name: d, url: domainHref(d, scheme) });
  }
  return out;
}

/** `host:20719 → 8080/tcp`, `host:30000-30010 → 30000-30010/udp` or `8080/tcp` for an unpublished port. */
export function mappingOf(p: Port, host: string | undefined): string {
  const target = `${range(p.target, p.span)}/${p.proto}`;
  const addr = p.ip
    ? p.ip.includes(":") && !p.ip.startsWith("[")
      ? `[${p.ip}]`
      : p.ip
    : (host ?? "node");
  return p.host ? `${addr}:${range(p.host, p.span)} → ${target}` : target;
}
