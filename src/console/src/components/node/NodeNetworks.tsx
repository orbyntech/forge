// Node › Networks (design/plans/mockups/node.md): the interfaces the agent
// reports, the cluster mesh address, connectivity to the other nodes, and the
// node's Docker networks. Host networks as their own entity are not built.
import { Network } from "lucide-react";

import { isDockerUnavailable, isMissingEndpoint, useDockerNetworks } from "../../api/dockerResources";
import { useConnectivity, useServers } from "../../api/hooks";
import { nodeInterfaces } from "../../api/infra";
import type { Server } from "../../api/types";
import { leaseOf, useClusterFabric } from "../IpTag";
import { NetChip } from "../infra/parts";
import { CopyButton } from "../ui";
import { DataTable } from "../ui/datatable";
import { Card, FEmpty, Hint } from "../ui/forge";
import { Connectivity } from "./Connectivity";

/** `2/3 reachable` for one network; `—` without peers on it. */
function PeerCount({ c, checked }: { c?: { total: number; up: number }; checked: boolean }) {
  if (!c || !c.total) return <span className="faint">—</span>;
  if (!checked) return <span className="muted">{c.total} peer{c.total === 1 ? "" : "s"} · not checked</span>;
  return <span className={c.up < c.total ? "t-warn" : undefined}>{c.up}/{c.total} reachable</span>;
}

/** Interfaces, mesh address, peers and Docker networks of one node. */
export function NodeNetworks({ node }: { node: Server }) {
  const ifaces = nodeInterfaces(node);
  const fabric = useClusterFabric(node.cluster_id).data;
  const mesh = leaseOf(fabric, "node", node.id);
  const docker = useDockerNetworks(node.id, node.status === "online");
  const noDocker = docker.error && (isDockerUnavailable(docker.error) || isMissingEndpoint(docker.error));
  const probes = useConnectivity(node.id).data;
  const servers = useServers().data;
  const runs = Array.isArray(probes?.runs) ? probes.runs : [];
  const last = runs[runs.length - 1];
  const results = Array.isArray(last?.results) ? last.results : [];

  // Peers with an address on the same network, and how many answered the last probe.
  const peersOn = (cidr?: string) => {
    if (!cidr) return undefined;
    const on = (Array.isArray(servers) ? servers : []).filter((s) => s.id !== node.id && nodeInterfaces(s).some((i) => i.cidr === cidr));
    const up = on.filter((s) => results.some((r) => r.server_id === s.id && r.reachable)).length;
    return { total: on.length, up };
  };

  return (
    <div className="col">
      <Card title="Interfaces" icon={<span className="hd-ic"><Network className="i" /></span>} aside={<span className="xs faint">IPv4 addresses from the agent's facts</span>} flush>
        {ifaces.length === 0 && !mesh ? (
          <FEmpty icon={<Network className="i" />} title="No interfaces reported">
            The agent reports them when it collects facts (on connect, then daily). Run <b>Collect facts</b> from the Settings tab.
          </FEmpty>
        ) : (
          <div className="tscroll">
            <table className="t">
              <thead>
                <tr>
                  <th>Device</th>
                  <th>Network</th>
                  <th>Address</th>
                  <th>Peers</th>
                  <th />
                </tr>
              </thead>
              <tbody>
                {ifaces.map((i) => (
                  <tr key={`${i.name}:${i.address}`}>
                    <td data-label="Device" className="mono nm">{i.name}</td>
                    <td data-label="Network">{i.cidr ? <NetChip label={i.cidr} /> : <span className="faint">—</span>}</td>
                    <td data-label="Address" className="mono">
                      {i.address}
                      {i.prefix !== undefined && <span className="faint">/{i.prefix}</span>}
                    </td>
                    <td data-label="Peers" className="sm">
                      <PeerCount c={peersOn(i.cidr)} checked={!!last} />
                    </td>
                    <td className="r">
                      <CopyButton text={i.address} />
                    </td>
                  </tr>
                ))}
                {mesh && (
                  <tr>
                    <td data-label="Device" className="mono nm">forge-mesh</td>
                    <td data-label="Network">{fabric?.spec?.subnet ? <NetChip label={`forge-mesh · ${fabric.spec.subnet}`} /> : <span className="faint">—</span>}</td>
                    <td data-label="Address" className="mono">{mesh}</td>
                    <td data-label="Peers" className="sm faint">—</td>
                    <td className="r">
                      <CopyButton text={mesh} />
                    </td>
                  </tr>
                )}
              </tbody>
            </table>
          </div>
        )}
      </Card>

      <Connectivity node={node} />

      <div>
        <h3 className="mb sm" style={{ marginTop: 0 }}>Docker networks on this node</h3>
        {node.status !== "online" ? (
          <Hint>The node is not online, so its Docker networks can't be read.</Hint>
        ) : noDocker ? (
          <Card>
            <FEmpty title="No Docker on this node">Docker is not installed or not reachable here. Native services (Linux daemons) use the host network.</FEmpty>
          </Card>
        ) : (
          <DataTable
            rows={docker.data}
            rowKey={(n) => n.id || n.name}
            loading={docker.isLoading}
            error={docker.error}
            noun="networks"
            text={(n) => `${n.name} ${n.driver} ${n.subnets.join(" ")}`}
            quick={{ get: (n) => n.driver || "—", tone: () => "" }}
            columns={[
              { id: "name", header: "Name", sort: (n) => n.name, cell: (n) => <span className="mono nm">{n.name}</span> },
              { id: "driver", header: "Driver", sort: (n) => n.driver, cell: (n) => n.driver || "—" },
              { id: "scope", header: "Scope", cell: (n) => n.scope ?? "—" },
              { id: "subnet", header: "Subnet", cell: (n) => (n.subnets.length ? <span className="mono">{n.subnets.join(", ")}</span> : <span className="faint">—</span>) },
              { id: "containers", header: "Containers", right: true, sort: (n) => n.containers, cell: (n) => n.containers },
            ]}
          />
        )}
      </div>
    </div>
  );
}
