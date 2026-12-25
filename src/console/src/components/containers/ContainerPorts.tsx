import { ArrowRight, ExternalLink, Lock } from "lucide-react";

import { isLoopbackHost } from "../../api/hooks";
import { CopyIcon, Tip } from "../ui";

/** One port line from the agent: `ip:host->container/proto` or `container/proto`. */
interface PortMap {
  ip?: string;
  /** Every address this mapping listens on. */
  ips?: string[];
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

const isLocal = (p: PortMap) => LOOPBACK.has(p.ip ?? "") || isLoopbackHost(p.ip ?? "");
const width = (p: PortMap) => (ANY.has(p.ip ?? "") ? 2 : isLocal(p) ? 0 : 1);

/** `ip:port`, with the brackets an IPv6 address needs. */
const socket = (ip: string, port: number | undefined) => `${ip.includes(":") ? `[${ip}]` : ip}:${port}`;

/** The addresses a published port answers on, and who can reach each. */
function bindings(p: PortMap, address: string | undefined): { at: string; who: string }[] {
  const ips = [...new Set(p.ips ?? [p.ip ?? ""])];
  const any = ips.filter((ip) => ANY.has(ip));
  // Listening on every address covers the others; name one people can use.
  if (any.length) {
    const wild = any.map((ip) => (ip === "::" ? "[::]" : ip || "0.0.0.0")).join(", ");
    return [{ at: socket(address ?? "0.0.0.0", p.host), who: `Every address of the node (${wild})${address ? "" : ". Its own address is not known, so there is no link"}` }];
  }
  return ips.map((ip) => ({ at: socket(ip, p.host), who: isLoopbackHost(ip) || LOOPBACK.has(ip) ? "This node only" : "Whoever can reach this address" }));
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
    const ips = [...(seen?.ips ?? []), p.ip ?? ""];
    // Keep the widest binding: "any" beats a specific address beats loopback.
    published.set(key, { ...(seen && width(seen) >= width(p) ? seen : p), ips });
  }

  // A container port that is also published is not listed again as exposed.
  for (const p of published.values()) exposed.delete(`${p.container}/${p.proto}`);

  return { published: [...published.values()].sort((a, b) => (a.host ?? 0) - (b.host ?? 0)), exposed: [...exposed] };
}

/** Where a browser can open a published port, if anywhere. */
function linkOf(p: PortMap, address: string | undefined): string | undefined {
  if (p.proto !== "tcp" || isLocal(p)) return undefined;

  const host = ANY.has(p.ip ?? "") ? address : p.ip;
  if (!host) return undefined;

  // http unless the port is the usual TLS one; a TLS-only service on another
  // port needs the address typed with https.
  const scheme = p.host === 443 || p.host === 8443 ? "https" : "http";
  return `${scheme}://${socket(host, p.host)}`;
}

/** A container's ports as compact chips; reachable ones open in a new tab. */
export function ContainerPorts({ ports, address }: { ports: string[]; address?: string }) {
  const { published, exposed } = normalise(ports);
  if (!published.length && !exposed.length) return <span className="text-faint">—</span>;

  const shown = published.slice(0, SHOWN);
  const rest = published.length - shown.length;

  return (
    <Tip content={<PortList published={published} exposed={exposed} address={address} />}>
      <div className="ct-ports" tabIndex={0} aria-label={`${published.length} published, ${exposed.length} internal ports`}>
        {shown.map((p) => {
          const href = linkOf(p, address);
          const key = `${p.host}-${p.container}-${p.proto}`;
          const label = (
            <>
              {isLocal(p) && <Lock className="i" aria-label="This node only" />}
              <b>{p.host}</b>
              {p.host !== p.container && (
                <>
                  <ArrowRight className="i" aria-label="to" />
                  {p.container}
                </>
              )}
              {p.proto !== "tcp" && <span className="faint">{p.proto}</span>}
            </>
          );

          return href ? (
            <a key={key} href={href} target="_blank" rel="noreferrer noopener" aria-label={`Open ${href}`}>
              {label}
              <ExternalLink className="i" />
            </a>
          ) : (
            <span key={key}>{label}</span>
          );
        })}
        {rest > 0 && <em>+{rest}</em>}
        {!published.length && exposed.map((e) => <em key={e}>{e.replace(/\/tcp$/, "")} internal</em>)}
      </div>
    </Tip>
  );
}

/** Every port with its full address, for the hover card. */
function PortList({ published, exposed, address }: { published: PortMap[]; exposed: string[]; address?: string }) {
  return (
    <ul className="ct-portlist">
      {published.flatMap((p) => {
        const href = linkOf(p, address);
        return bindings(p, address).map((b) => (
          <li key={`${b.at}-${p.container}-${p.proto}`}>
            <div className="min-w-0 grow">
              <div className="font-mono break-all">
                <b>{b.at}</b> <span className="text-faint">→</span> {p.container}/{p.proto}
              </div>
              <div className="text-2xs text-muted">{b.who}</div>
            </div>
            <CopyIcon text={b.at} label={`Copy ${b.at}`} />
            {href?.endsWith(`//${b.at}`) && (
              <a href={href} target="_blank" rel="noreferrer noopener" aria-label={`Open ${href}`} title={`Open ${href}`} className="inline-grid size-6 place-items-center rounded text-faint hover:bg-panel-2 hover:text-fg">
                <ExternalLink className="size-3.5" />
              </a>
            )}
          </li>
        ));
      })}
      {exposed.map((e) => (
        <li key={e}>
          <div className="min-w-0 grow">
            <div className="font-mono">
              <b>{e}</b>
            </div>
            <div className="text-2xs text-muted">Not published: containers on the same network only</div>
          </div>
        </li>
      ))}
    </ul>
  );
}
