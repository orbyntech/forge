// Node › Overview right column (design/plans/mockups/node.html#overview): the
// System card (OS, agent, Docker, group, labels, interfaces, heartbeat) and the
// services that have a replica on this node.
import { Link } from "@tanstack/react-router";
import { Box, Layers, Workflow } from "lucide-react";

import { isDockerUnavailable, isMissingEndpoint, useDockerNetworks } from "../../api/dockerResources";
import { useDockerEndpoint } from "../../api/docker";
import { useWorkloads } from "../../api/explorer";
import { useLatestMetrics } from "../../api/hooks";
import { nodeInterfaces } from "../../api/infra";
import { nodeFacts, type Server } from "../../api/types";
import { GroupChip, nodeGroup, useNodeGroups } from "../cluster/groups";
import { nodeOs, nodeSpecs } from "../infra/parts";
import { leaseOf, useClusterFabric } from "../IpTag";
import { TagEditor } from "../TagEditor";
import { CopyIcon, Skeleton, ago, bytes, time } from "../ui";
import { Card, FEmpty, Hint, StatusBadge, type FTone } from "../ui/forge";
import { runStatus } from "./services/ServiceStatus";

/** The node's group chip (its `group:` tag, in the fleet's group colour); nothing without one. */
export function NodeGroupChip({ node }: { node: Server }) {
  const g = useNodeGroups([node])[0];
  return g && !g.ungrouped ? <GroupChip group={g} /> : null;
}

/** Docker on this node: the engine version when the API endpoint knows it, else whether Docker answers at all. */
function DockerVersion({ node }: { node: Server }) {
  const online = node.status === "online";
  const ep = useDockerEndpoint(node.id).data;
  const nets = useDockerNetworks(node.id, online);
  if (ep?.engine_version) return <span className="mono sm">{ep.engine_version}</span>;
  if (nets.data) return <span title="The Docker API endpoint is not enabled, so the engine version is not known">installed</span>;
  if (nets.error && isMissingEndpoint(nets.error)) return <span className="faint" title="This server can't report Docker on its nodes">—</span>;
  if (nets.error && isDockerUnavailable(nets.error)) return <span className="muted">not installed</span>;
  return <span className="faint">{online ? "…" : "—"}</span>;
}

const dash = <span className="faint">—</span>;

/** OS, kernel, agent, Docker, group, labels, interfaces and heartbeat. */
export function SystemCard({ node, canEdit }: { node: Server; canEdit: boolean }) {
  const f = nodeFacts(node);
  const live = useLatestMetrics().data;
  const specs = nodeSpecs(node, live && typeof live === "object" ? live[node.id] : undefined);
  const fabric = useClusterFabric(node.cluster_id).data;
  const mesh = leaseOf(fabric, "node", node.id);
  const ifaces = nodeInterfaces(node);
  return (
    <Card title="System" aside={<span className="xs faint" title={f.collected_at_ms ? time(f.collected_at_ms) : undefined}>{f.collected_at_ms ? `facts ${ago(f.collected_at_ms)}` : "no facts yet"}</span>}>
      <dl className="dl">
        <dt>OS</dt>
        <dd>{nodeOs(node)}</dd>
        <dt>Kernel</dt>
        <dd className="mono sm">{f.kernel ?? dash}</dd>
        <dt>CPU / RAM</dt>
        <dd>{[specs.cpus && `${specs.cpus} vCPU`, specs.mem && bytes(specs.mem), f.arch ?? (node.arch || undefined)].filter(Boolean).join(" · ") || dash}</dd>
        <dt>Disk</dt>
        <dd>{specs.disk ? bytes(specs.disk) : dash}</dd>
        <dt>Agent</dt>
        <dd className="mono sm">{f.agent_version ?? (node.agent_version || "—")}</dd>
        <dt>Docker</dt>
        <dd>
          <DockerVersion node={node} />
        </dd>
        <dt>Group</dt>
        <dd>{nodeGroup(node) ? <NodeGroupChip node={node} /> : <span className="faint" title="Add a group:<name> tag to put the node in a group">—</span>}</dd>
        <dt>Labels</dt>
        <dd>
          <TagEditor kind="server" id={node.id} canEdit={canEdit} />
        </dd>
        <dt>Interfaces</dt>
        <dd>
          {ifaces.length || mesh ? (
            <>
              {ifaces.map((i) => (
                <div key={`${i.name}:${i.address}`} className="row mono sm" style={{ gap: 6 }}>
                  <span className="muted">{i.name}</span>
                  <span className="trunc" title={i.address}>
                    {i.address}
                  </span>
                  <CopyIcon text={i.address} label={`Copy ${i.address}`} />
                </div>
              ))}
              {mesh && (
                <div className="row mono sm" style={{ gap: 6 }}>
                  <span className="muted">forge-mesh</span>
                  <span className="trunc">{mesh}</span>
                  <CopyIcon text={mesh} label={`Copy ${mesh}`} />
                </div>
              )}
            </>
          ) : (
            dash
          )}
        </dd>
        <dt>Heartbeat</dt>
        <dd title={node.last_seen_at ? time(node.last_seen_at) : undefined}>{node.last_seen_at ? ago(node.last_seen_at) : "never"}</dd>
      </dl>
      {f.log_listener_blocked && (
        <div className="mt">
          <Hint tone="warn">Structured logs from containers can't reach this node's log listener: {f.log_listener_blocked}. Container stdout is still collected.</Hint>
        </div>
      )}
    </Card>
  );
}

const KIND_ICON: Record<string, typeof Box> = { container: Box, systemd: Workflow, "compose-service": Layers };
const TONE: Record<string, FTone> = { ok: "ok", warn: "warn", bad: "bad", muted: "" };

/** Rows the card shows in full; a longer list scrolls inside it. */
const SHORT = 8;
/** Copies that need a look come first, so the scroll never hides them. */
const RANK: Record<string, number> = { bad: 0, warn: 1 };

/** Every service with a placement on this node, with its environment and the state on this node. */
export function ReplicasCard({ node }: { node: Server }) {
  const w = useWorkloads();
  const here = w.rows.flatMap((r) => {
    const p = r.s.placements.find((x) => x.serverId === node.id);
    return p ? [{ r, st: runStatus(p.instance, node) }] : [];
  });
  here.sort((a, b) => (RANK[a.st.tone] ?? 2) - (RANK[b.st.tone] ?? 2) || a.r.s.name.localeCompare(b.r.s.name));
  const card = (
    <Card title="Replicas here" aside={here.length ? <span className="xs faint">{here.length}</span> : undefined}>
      {w.isLoading && !here.length ? (
        <Skeleton rows={2} />
      ) : here.length === 0 ? (
        <FEmpty title="Nothing placed on this node">
          Place a service from its page under <Link to="/services">Services</Link>.
        </FEmpty>
      ) : (
        <div className="col" style={{ gap: 0 }}>
          {here.map(({ r, st }) => {
            const Icon = KIND_ICON[r.s.runtime] ?? Box;
            return (
              <div key={r.s.id} className="row" style={{ padding: "5px 0" }}>
                <Icon className="i faint" aria-hidden />
                <span className="grow row" style={{ gap: 6 }}>
                  <Link to="/services/$serviceId" params={{ serviceId: r.s.id }} className="trunc" title={r.s.name}>
                    {r.s.name}
                  </Link>
                  <span className="xs faint trunc" title={`${r.project.name} / ${r.env.name}`}>
                    {r.project.name} / {r.env.name}
                  </span>
                </span>
                <span title={st.why}>
                  <StatusBadge status={st.label} tone={TONE[st.tone] ?? ""} />
                </span>
              </div>
            );
          })}
        </div>
      )}
    </Card>
  );
  return here.length > SHORT ? <div className="fillcol">{card}</div> : card;
}
