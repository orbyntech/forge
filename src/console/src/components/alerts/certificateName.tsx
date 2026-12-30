// Certificates in alarms by name: an uploaded one, or "shop on lab-a" for one
// of Let's Encrypt, which leads to its endpoint.
import { Link } from "@tanstack/react-router";

import { useServers } from "../../api/hooks";
import { useCertificates, useSites } from "../../api/ingress";
import { nodeName } from "../../api/types";
import { certificateName, siteOfCertificate } from "../../lib/certificates";
import { shortId } from "../../lib/shortId";

/** Names certificate ids; loads the lists only when `enabled`. */
export function useCertificateNames(enabled: boolean): (id: string) => string {
  const sites = useSites(enabled).data;
  const uploaded = useCertificates(enabled).data;
  const nodes = useServers().data;

  return (id) =>
    certificateName(id, {
      sites: sites ?? [],
      uploaded: uploaded ?? [],
      nodeName: (server) => {
        const n = (nodes ?? []).find((x) => x.id === server);
        return n ? nodeName(n) : shortId(server);
      },
    });
}

export function CertificateLink({ id }: { id: string }) {
  const name = useCertificateNames(true)(id);
  const siteId = siteOfCertificate(id);
  const cls = "text-accent hover:underline";

  return siteId ? (
    <Link to="/ingress/endpoints/$siteId" params={{ siteId }} className={cls}>
      {name}
    </Link>
  ) : (
    <Link to="/ingress" className={cls}>
      {name}
    </Link>
  );
}
