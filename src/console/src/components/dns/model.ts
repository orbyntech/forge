// DNS records: the editable types and the wire format of each.
export interface Rec {
  name: string;
  type: string;
  ttl: number;
  contents: string[];
}
export interface Zone {
  name: string;
  serial: number;
}
export interface NodeResult<T> {
  status: "succeeded" | "failed" | "running";
  result?: T;
  error?: string;
}

/** Per-type help so the form says what a value looks like. */
export const TYPES: Record<string, { hint: string; placeholder: string; target?: boolean; priority?: boolean; tone: string }> = {
  A: { hint: "IPv4 address", placeholder: "203.0.113.10", tone: "text-accent" },
  AAAA: { hint: "IPv6 address", placeholder: "2001:db8::10", tone: "text-accent" },
  CNAME: { hint: "Another hostname (alias). Only one value.", placeholder: "app.example.com", target: true, tone: "text-ok" },
  TXT: { hint: "Text; quotes are added for you", placeholder: "v=spf1 include:_spf.example.com ~all", tone: "text-warn" },
  MX: { hint: "Mail server hostname", placeholder: "mail.example.com", target: true, priority: true, tone: "text-ok" },
  NS: { hint: "Name server hostname", placeholder: "ns1.example.com", target: true, tone: "text-muted" },
  SRV: { hint: "weight port target, e.g. 5 5060 sip.example.com", placeholder: "5 5060 sip.example.com", priority: true, tone: "text-muted" },
  CAA: { hint: "flags tag value", placeholder: '0 issue "letsencrypt.org"', tone: "text-muted" },
};
export const EDITABLE = Object.keys(TYPES);
export const TTLS = [
  [60, "1 min"],
  [300, "5 min"],
  [3600, "1 hour"],
  [86400, "1 day"],
] as const;

export const ttlText = (s: number) => (s % 86400 === 0 ? `${s / 86400}d` : s % 3600 === 0 ? `${s / 3600}h` : s % 60 === 0 ? `${s / 60}m` : `${s}s`);
export const dot = (h: string) => (h.endsWith(".") ? h : `${h}.`);

/** Turns what the user typed into what PowerDNS stores. */
export function toWire(type: string, value: string, priority: number): string {
  let v = value.trim();
  if (type === "TXT" && !v.startsWith('"')) v = `"${v.replace(/"/g, '\\"')}"`;
  if (type === "SRV") {
    const p = v.split(/\s+/);
    if (p.length === 3) p[2] = dot(p[2] ?? "");
    v = p.join(" ");
  }
  if (TYPES[type]?.target) v = dot(v);
  return TYPES[type]?.priority ? `${priority} ${v}` : v;
}
/** And back, for editing. */
export function fromWire(type: string, content: string): { value: string; priority: number } {
  let v = content;
  let priority = 10;
  if (TYPES[type]?.priority) {
    const [p, ...rest] = v.split(" ");
    priority = Number(p) || 0;
    v = rest.join(" ");
  }
  if (type === "TXT" && v.startsWith('"') && v.endsWith('"')) v = v.slice(1, -1).replace(/\\"/g, '"');
  if (TYPES[type]?.target && v.endsWith(".")) v = v.slice(0, -1);
  return { value: v, priority };
}

/** "shop.example.com." in zone "example.com." → "shop"; the apex → "@". */
export const relName = (name: string, zone: string) => (name === zone ? "@" : name.endsWith(`.${zone}`) ? name.slice(0, -zone.length - 1) : name);
