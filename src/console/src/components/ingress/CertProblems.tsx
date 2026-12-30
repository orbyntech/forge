import type { Site } from "../../api/ingress";
import { certState } from "../../lib/certificates";

/** One line for each edge whose Let's Encrypt certificate leaves domains out or does not renew, with the reason. */
export function CertProblems({ site, host }: { site: Site; host: (id: string) => string }) {
  return site.config.edges.map((e) => {
    const st = certState(site.edge_status[e]?.cert, site.config.spec.domains);
    if (!st.why) return null;

    return (
      <p key={e} className={`mt-1 text-xs [overflow-wrap:anywhere] select-text ${st.tone === "bad" ? "text-bad" : "text-warn"}`}>
        <b className="font-medium">{host(e)}</b>: {st.why}
      </p>
    );
  });
}
