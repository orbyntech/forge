// Which sites that are not Forge's a cluster profile acts on. Pure.
import type { IngressSpec, LiveResponse } from "../../api/ingress";

/** Site names shown before "and N more". */
const SHOWN = 5;

/** "a, b and 5 more". */
function namesText(names: readonly string[]): string {
  const more = names.length - SHOWN;
  return more > 0 ? `${names.slice(0, SHOWN).join(", ")} and ${more} more` : names.join(", ");
}

/**
 * The edges of `ingress` with sites of others its custom block acts on; none without a custom block.
 * An edge that has not answered (or runs an older agent) is listed too: its sites are not known.
 */
export function othersTouched(ingress: IngressSpec | null, live: LiveResponse | undefined, nameOf: (id: string) => string): { edge: string; sites: string }[] {
  if (!ingress?.nginx.custom.trim()) return [];

  return ingress.edges.flatMap(({ server_id }) => {
    const sites = live?.edges?.[server_id]?.state?.other_sites;
    if (!sites) return [{ edge: nameOf(server_id), sites: "not known yet" }];
    return sites.length ? [{ edge: nameOf(server_id), sites: namesText(sites) }] : [];
  });
}
