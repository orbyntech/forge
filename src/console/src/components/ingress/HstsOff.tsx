import { type Site, useSites } from "../../api/ingress";

const SHOWN = 6;

/** The HTTPS endpoints of a cluster that have HSTS off, by first hostname. */
export const hstsOff = (sites: readonly Pick<Site, "name" | "config">[], clusterId: string): string[] =>
  sites
    .filter(({ config: c }) => (c.placement.kind === "cluster" ? c.placement.cluster_id : c.cluster_id) === clusterId && c.spec.tls !== "off" && c.spec.hsts === false)
    .map((s) => s.config.spec.domains[0] ?? s.name)
    .sort();

/**
 * Names the endpoints that send no HSTS header although new ones do. Until
 * 0.1.14 the cluster's setting covered them too, so an edge may still send it
 * for them; applying ends that, which nobody should find out afterwards.
 */
export function HstsOff({ clusterId }: { clusterId: string }) {
  const off = hstsOff(useSites().data ?? [], clusterId);
  if (!off.length) return null;
  const more = off.length - SHOWN;
  return (
    <p className="text-2xs text-warn">
      HSTS is off for {off.slice(0, SHOWN).join(", ")}
      {more > 0 && ` and ${more} more`}. If an edge still sends the header there, it stops with the next apply. To keep it, turn HSTS on in the endpoint first.
    </p>
  );
}
