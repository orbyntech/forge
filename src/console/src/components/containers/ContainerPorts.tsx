import { ExternalLink } from "lucide-react";

import { isLoopbackHost } from "../../api/hooks";

/** One port line from the agent: `ip:host->container/proto` or `container/proto`. */
interface PortMap {
  ip?: string;
  host?: number;
  container: number;
  proto: string;
}

const LOOPBACK = new Set(["127.0.0.1", "::1"]);
const ANY = new Set(["0.0.0.0", "::", ""]);
/** Chips shown before the rest fold into "+N". */
const SHOWN = 2;

function parse(s: string): PortMap | undefined {
  const m = /^(?:(.*):(\d+)->)?(\d+)\/(\w+)$/.exec(s.trim());
  if (!m) return undefined;
  return { ip: m[1], host: m[2] ? Number(m[2]) : undefined, container: Number(m[3]), proto: m[4] ?? "tcp" };
}

/** Published first, IPv4 and IPv6 bindings of one mapping merged. */
function normalise(ports: string[]) {
  const published = new Map<string, PortMap>();
  const exposed = new Set<string>();

  for (const p of ports.map(parse)) {
    if (!p) continue;

    if (p.host === undefined) {
      exposed.add(`${p.container}/${p.proto}`);
      continue;
    }

    const key = `${p.host}->${p.container}/${p.proto}`;
    const seen = published.get(key);
    // Keep the widest binding: "any" beats a specific address beats loopback.
    if (!seen || (ANY.has(p.ip ?? "") && !ANY.has(seen.ip ?? ""))) published.set(key, p);
  }

  // A container port that is also published is not listed again as exposed.
  for (const p of published.values()) exposed.delete(`${p.container}/${p.proto}`);

  return { published: [...published.values()].sort((a, b) => (a.host ?? 0) - (b.host ?? 0)), exposed: [...exposed] };
}

/** Where a published port can be opened from, or why it can't. */
function target(p: PortMap, address: string | undefined): { href?: string; why?: string } {
  if (p.proto !== "tcp") return { why: `${p.proto.toUpperCase()} port` };
  if (LOOPBACK.has(p.ip ?? "") || isLoopbackHost(p.ip ?? "")) return { why: `Bound to ${p.ip} only: reachable from the node itself` };

  const host = ANY.has(p.ip ?? "") ? address : p.ip;
  if (!host) return { why: "The node's address is unknown" };

  const h = host.includes(":") ? `[${host}]` : host;
  // http unless the port is the usual TLS one; a TLS-only service on another
  // port needs the address typed with https.
  const scheme = p.host === 443 || p.host === 8443 ? "https" : "http";
  return { href: `${scheme}://${h}:${p.host}` };
}

/** A container's ports as compact chips; reachable ones open in a new tab. */
export function ContainerPorts({ ports, address }: { ports: string[]; address?: string }) {
  const { published, exposed } = normalise(ports);
  if (!published.length && !exposed.length) return <span className="text-faint">—</span>;

  const shown = published.slice(0, SHOWN);
  const rest = published.length - shown.length;
  const all = [...published.map((p) => `${p.ip || "*"}:${p.host} → ${p.container}/${p.proto}`), ...exposed.map((e) => `${e} (not published)`)].join("\n");
  const chip = "inline-flex items-center gap-1 rounded border border-line px-1.5 py-0.5 font-mono text-[11px] tabular-nums whitespace-nowrap";

  return (
    <div className="flex max-w-[220px] flex-wrap items-center gap-1" title={all}>
      {shown.map((p) => {
        const t = target(p, address);
        const label = p.host === p.container ? `${p.host}` : `${p.host}→${p.container}`;
        return t.href ? (
          <a
            key={`${p.host}-${p.container}-${p.proto}`}
            href={t.href}
            target="_blank"
            rel="noreferrer noopener"
            className={`${chip} text-accent hover:bg-accent-soft`}
            title={`Open ${t.href}`}
          >
            {label}
            <ExternalLink className="size-3" />
          </a>
        ) : (
          <span key={`${p.host}-${p.container}-${p.proto}`} className={`${chip} text-muted`} title={t.why}>
            {label}
            {LOOPBACK.has(p.ip ?? "") && <span className="text-faint">lo</span>}
          </span>
        );
      })}
      {(rest > 0 || exposed.length > 0) && (
        <span className="text-[11px] whitespace-nowrap text-faint">
          {rest > 0 && `+${rest}`}
          {rest > 0 && exposed.length > 0 && " · "}
          {exposed.length > 0 && `${exposed.length} internal`}
        </span>
      )}
    </div>
  );
}
