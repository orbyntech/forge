import { Link } from "@tanstack/react-router";
import { Container, Layers } from "lucide-react";

import { useServers } from "../../api/hooks";
import { useStack } from "../../api/stacks";
import type { Environment, Service } from "../../api/types";
import { InstanceStateChip, liveState } from "../InstanceState";
import { PinToggle } from "../Pins";
import { ServicePorts } from "../tunnels/ServicePorts";
import { ago } from "../ui";
import { Card, PageHead, StatusBadge } from "../ui/forge";
import { KindBadge } from "../workloads/bits";
import { shortId } from "../../lib/shortId";

/** "container-name" link to the container page on `nodeId`. */
function ContainerLink({ nodeId, name }: { nodeId: string; name: string }) {
  return (
    <Link to="/nodes/$nodeId/containers/$containerId" params={{ nodeId, containerId: name }} className="row mono xs muted" style={{ gap: 4 }} title={`Open container ${name}`}>
      <Container className="i" />
      <span className="trunc">{name}</span>
    </Link>
  );
}

const deployWord = (s: string | undefined) => (s === "deployed" ? "succeeded" : s === "failed" || s === "stranded" ? "failed" : s === "drifted" ? "degraded" : s?.endsWith("ing") ? "deploying" : "pending");

/** A service registered from a compose stack: read-only; changes go through its stack. */
export function StackServiceDetail({ a, env }: { a: Service; env?: Environment }) {
  const envName = env?.name ?? a.environment_name;
  const instances = Array.isArray(a.instances) ? a.instances : [];
  const nodes = useServers().data ?? [];
  const hostOf = (id: string) => nodes.find((n) => n.id === id)?.hostname ?? shortId(id);
  const ports = Array.isArray(a.spec?.ports) ? a.spec.ports.map((p) => (typeof p === "string" ? p : JSON.stringify(p))) : [];
  // Container names come from the stack's last `compose ps` on each node.
  const stack = useStack(a.spec?.stack_id).data;
  const containersOn = (serverId: string): string[] => {
    const n = (stack?.nodes ?? []).find((x) => x.server_id === serverId);
    return (Array.isArray(n?.state) ? n.state : []).filter((x) => x.service === a.spec?.service && x.name).map((x) => x.name);
  };
  return (
    <>
      <PageHead
        title={a.name}
        sub={
          <span className="row wrap" style={{ gap: 6 }}>
            <KindBadge runtime={a.runtime} />
            {a.spec?.image && <span className="mono sm">{a.spec.image}</span>}
            <span className="faint sm">updated {ago(a.updated_at)}{envName ? ` · ${envName}` : ""}</span>
          </span>
        }
        actions={
          <>
            <PinToggle kind="service" id={a.id} label={a.name} />
            {a.spec?.stack_id && (
              <Link to="/stacks/$stackId" params={{ stackId: a.spec.stack_id }} className="btn pri">
                <Layers className="i" />
                Open stack
              </Link>
            )}
          </>
        }
      />
      <div className="hint mb">
        <Layers className="i" />
        <div className="grow">This service comes from the compose stack {a.spec?.stack ?? ""}. Edit, deploy, start, stop and remove it on the stack; here it is read-only.</div>
      </div>
      <div className="split">
        <Card title={`Nodes · ${instances.length}`} flush>
          {instances.length === 0 ? (
            <p className="sm muted" style={{ padding: 14, margin: 0 }}>
              Not running on any node.
            </p>
          ) : (
            <div className="tscroll">
              <table className="t dense">
                <thead>
                  <tr>
                    <th>Node</th>
                    <th>Container</th>
                    <th>Deploy</th>
                    <th>State</th>
                  </tr>
                </thead>
                <tbody>
                  {instances.map((i) => (
                    <tr key={i.server_id}>
                      <td data-label="Node">
                        <Link to="/nodes/$nodeId" params={{ nodeId: i.server_id }} className="nm">
                          {hostOf(i.server_id)}
                        </Link>
                      </td>
                      <td data-label="Container">{containersOn(i.server_id).length ? containersOn(i.server_id).map((name) => <ContainerLink key={name} nodeId={i.server_id} name={name} />) : <span className="faint" title="No container reported by the stack on this node yet">—</span>}</td>
                      <td data-label="Deploy">
                        <StatusBadge status={deployWord(i.status)} label={i.status || "—"} />
                      </td>
                      <td data-label="State">
                        <InstanceStateChip s={liveState(i, nodes.find((n) => n.id === i.server_id))} />
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </Card>
        <Card title="Details">
          <dl className="dl sm">
            <dt>Stack</dt>
            <dd>{a.spec?.stack_id ? <Link to="/stacks/$stackId" params={{ stackId: a.spec.stack_id }}>{a.spec?.stack ?? "—"}</Link> : (a.spec?.stack ?? "—")}</dd>
            <dt>Service</dt>
            <dd className="mono">{a.spec?.service ?? "—"}</dd>
            <dt>Image</dt>
            <dd className="mono">{a.spec?.image || "—"}</dd>
            <dt>Ports</dt>
            <dd className="mono">{ports.length ? ports.join(", ") : "—"}</dd>
          </dl>
        </Card>
      </div>
      <div className="mt">
        <ServicePorts kind="stack" service={a.spec?.stack_id} only={a.spec?.service} />
      </div>
    </>
  );
}
