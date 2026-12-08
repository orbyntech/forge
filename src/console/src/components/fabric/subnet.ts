// Subnet maths of the cluster network form: validation, the address
// layout (mirrors forge_catalog::fabric::Layout) and overlap checks.

/** Docker name of the cluster container network: `forge-` + the interface name (`forge` + first 6 alphanumerics of the cluster id). */
export function meshNetworkName(clusterId: string): string {
  return `forge-forge${clusterId.replace(/[^a-z0-9]/gi, "").slice(0, 6).toLowerCase()}`;
}
const CIDR = /^(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})\/(\d{1,2})$/;
export const validSubnet = (s: string) => {
  const m = CIDR.exec(s.trim());
  return !!m && m.slice(1, 5).every((o) => Number(o) <= 255) && Number(m[5]) >= 16 && Number(m[5]) <= 24;
};

const ip = (s: string) => s.split("/")[0]!.split(".").map(Number);
const add = (base: number[], off: number) => {
  const n = ((base[0]! << 24) >>> 0) + (base[1]! << 16) + (base[2]! << 8) + base[3]! + off;
  return [n >>> 24, (n >>> 16) & 255, (n >>> 8) & 255, n & 255].join(".");
};

/** What each region of the subnet is for (mirrors forge_catalog::fabric::Layout). */
export function layoutOf(subnet: string) {
  const prefix = Number(subnet.split("/")[1]);
  const base = ip(subnet);
  const size = 2 ** (32 - prefix);
  const large = prefix <= 20;
  const blockSize = large ? 256 : 16;
  const firstBlock = large ? 10 : 6;
  const blocks = Math.max(0, size / blockSize - firstBlock);
  const nodes: [number, number] = large ? [16, 254] : [16, 31];
  const services: [number, number] = large ? [256, 511] : [32, 95];
  return {
    rows: [
      { label: "Gateway & ingress VIPs", range: `${add(base, 1)} – ${add(base, 15)}`, tone: "bg-faint" },
      { label: "Node addresses", range: `${add(base, nodes[0])} – ${add(base, nodes[1])}`, tone: "bg-accent" },
      { label: "Service IPs", range: `${add(base, services[0])} – ${add(base, services[1])}`, tone: "bg-ok" },
      { label: `Instance blocks (/${large ? 24 : 28} per node)`, range: `${add(base, firstBlock * blockSize)} onward · ${blocks} blocks`, tone: "bg-warn" },
    ],
    maxNodes: Math.min(blocks, nodes[1] - nodes[0] + 1),
    services: services[1] - services[0] + 1,
  };
}

/** Whether two CIDR ranges share any address. */
export function overlaps(a: string, b: string) {
  const range = (s: string) => {
    const p = Number(s.split("/")[1]);
    const [o1, o2, o3, o4] = ip(s);
    const n = (((o1! << 24) >>> 0) + (o2! << 16) + (o3! << 8) + o4!) >>> 0;
    const size = 2 ** (32 - p);
    const start = n - (n % size);
    return [start, start + size - 1] as const;
  };
  const [a0, a1] = range(a);
  const [b0, b1] = range(b);
  return a0 <= b1 && b0 <= a1;
}
