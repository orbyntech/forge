import { useInstallations, useServers } from "../../api/hooks";
import { type DnsCfg, type Site, useClusterProfile } from "../../api/ingress";
import { shortId } from "../../lib/shortId";
import { ErrorNote, Field, Input, Select } from "../ui";
import { EdgeApplyStatus } from "./EdgeApplyStatus";
import { type EndpointForm, blankDns, lines, usePlacementOptions } from "./endpointForm";
import { Check, PlacementPicker, SectionHead } from "./EndpointParts";

/** Placement: the nodes that serve the endpoint, the last apply and DNS. */
export function PlacementSection({
  f,
  set,
  site,
}: {
  f: EndpointForm;
  set: (p: Partial<EndpointForm>) => void;
  site: Site;
}) {
  const opts = usePlacementOptions();
  const nodes = useServers().data ?? [];
  const installs = useInstallations().data ?? [];
  const host = (id: string) =>
    nodes.find((n) => n.id === id)?.hostname ?? shortId(id);
  const clusterId =
    f.placement.kind === "cluster" ? f.placement.cluster_id : undefined;
  const profileDns = useClusterProfile(clusterId).data?.profile?.ingress?.dns;
  const dnsNodes = nodes.filter((n) =>
    installs.some(
      (i) =>
        i.server_id === n.id &&
        i.package === "powerdns" &&
        i.status === "installed",
    ),
  );
  const dns = f.dns;
  const setDns = (p: Partial<DnsCfg>) =>
    set({ dns: { ...(dns ?? blankDns()), ...p } });
  const moved =
    JSON.stringify(f.placement) !== JSON.stringify(site.config.placement);
  return (
    <div className="space-y-5">
      <section>
        <SectionHead title="Served by" />
        {opts.error ? (
          <ErrorNote error={opts.error} />
        ) : (
          <PlacementPicker
            value={f.placement}
            onChange={(placement) => set({ placement })}
            opts={opts}
          />
        )}
        {moved && site.config.edges.length > 0 && (
          <p className="mt-2 text-xs text-warn">
            Moving the endpoint: remove it from its current edges first (row
            menu → Remove from edges), or its old config stays there.
          </p>
        )}
      </section>
      <section>
        <SectionHead
          title="Apply status"
          hint="Per edge, from the last Apply or Remove."
        />
        <EdgeApplyStatus site={site} host={host} />
      </section>
      <section>
        <SectionHead title="DNS" />
        {profileDns ? (
          <p className="text-xs text-muted">
            Published by the cluster's ingress profile (
            {host(profileDns.server_id)}, TTL {profileDns.ttl}s
            {profileDns.auto_failover
              ? ", records move off failed edges automatically"
              : ""}
            ). Change it on the Profile tab.
          </p>
        ) : (
          <>
            <Check
              checked={!!dns}
              onChange={(on) => set({ dns: on ? (dns ?? blankDns()) : null })}
            >
              Publish DNS records with PowerDNS when applying
            </Check>
            {dns && (
              <div className="mt-2 grid gap-3 sm:grid-cols-2">
                <Field
                  label="DNS node (PowerDNS installed)"
                  hint={
                    dnsNodes.length
                      ? undefined
                      : "No node has PowerDNS; install it from the App Store."
                  }
                >
                  <Select
                    value={dns.server_id}
                    onChange={(e) => setDns({ server_id: e.target.value })}
                  >
                    <option value="">Choose…</option>
                    {dnsNodes.map((n) => (
                      <option key={n.id} value={n.id}>
                        {n.hostname}
                      </option>
                    ))}
                  </Select>
                </Field>
                <Field label="Zone" hint="With the trailing dot.">
                  <Input
                    className="font-mono text-xs"
                    value={dns.zone}
                    onChange={(e) => setDns({ zone: e.target.value })}
                    placeholder="example.com."
                  />
                </Field>
                <Field
                  label="Edge addresses"
                  hint="Public IPs of the edges, active first."
                >
                  <Input
                    className="font-mono text-xs"
                    value={dns.addresses.join(", ")}
                    onChange={(e) =>
                      setDns({ addresses: lines(e.target.value) })
                    }
                    placeholder="192.0.2.10, 192.0.2.11"
                  />
                </Field>
                <div className="grid grid-cols-[1fr_90px] gap-2">
                  <Field label="Mode">
                    <Select
                      value={dns.mode}
                      onChange={(e) =>
                        setDns({ mode: e.target.value as DnsCfg["mode"] })
                      }
                    >
                      <option value="round_robin">Round robin</option>
                      <option value="active_standby">Active/standby</option>
                    </Select>
                  </Field>
                  <Field label="TTL (s)">
                    <Input
                      type="number"
                      min={30}
                      value={dns.ttl}
                      onChange={(e) => setDns({ ttl: Number(e.target.value) })}
                    />
                  </Field>
                </div>
              </div>
            )}
          </>
        )}
      </section>
    </div>
  );
}
