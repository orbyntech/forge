// Node › Settings: identity, placement (cluster and environment), SSH access,
// container telemetry, agent commands with the facts and recent jobs, and the
// danger zone (revoke, remove).
import { Link } from "@tanstack/react-router";
import { Activity, ArrowRightLeft, Boxes, Cpu, Fingerprint, Radio, ShieldX, Trash2, TriangleAlert } from "lucide-react";
import { useState } from "react";

import { useAllEnvironments, useAssignServer, useClusters, useJobs, useServerCommand } from "../../api/hooks";
import type { Server } from "../../api/types";
import { errorText, useToast } from "../../app/toast";
import { JobDetail } from "../JobsDrawer";
import { jobTitle, useJobNames } from "../jobMeta";
import { SshAccess } from "../SshAccess";
import { Input, Mono, Select, ago, time } from "../ui";
import { Card, StatusBadge } from "../ui/forge";
import { ContainerTelemetryPanel } from "./ContainerTelemetryPanel";
import { MoveClusterDialog } from "./MoveClusterDialog";
import { NodeCommands } from "./NodeCommands";
import { RevokeNodeDialog } from "./NodeDialogs";

const ic = (el: React.ReactNode) => <span className="hd-ic">{el}</span>;

/** The node's Settings tab. */
export function NodeSettings({ node: n, canManage, onRemoved }: { node: Server; canManage: boolean; onRemoved: () => void }) {
  const clusters = useClusters().data ?? [];
  const envs = useAllEnvironments().data ?? [];
  const jobs = useJobs().data ?? [];
  const command = useServerCommand();
  const assign = useAssignServer();
  const toast = useToast();
  const names = useJobNames();
  const [unit, setUnit] = useState("");
  const [lastJob, setLastJob] = useState<string>();
  const [moving, setMoving] = useState(false);
  const [revoking, setRevoking] = useState<"revoke" | "remove">();

  const cluster = clusters.find((c) => c.id === n.cluster_id);
  const online = n.status === "online";
  const revoked = n.status === "revoked";
  const nodeJobs = (Array.isArray(jobs) ? jobs : []).filter((j) => j.resource?.kind === "server" && j.resource?.id === n.id);
  const lastFacts = nodeJobs.find((j) => j.status === "succeeded" && (j.payload?.command as { type?: string } | undefined)?.type === "collect_facts");
  const rawFacts = lastFacts?.state?.output;
  const facts = rawFacts && typeof rawFacts === "object" && !Array.isArray(rawFacts) ? (rawFacts as Record<string, unknown>) : undefined;
  const offlineTitle = online ? undefined : "The agent must be online";

  const run = (cmd: Record<string, string>, label: string) =>
    command.mutate(
      { server: n.id, command: cmd },
      {
        onSuccess: (j) => {
          setLastJob(j.id);
          toast(`${label} sent to ${n.hostname}`);
        },
        onError: (e) => toast(errorText(e), "error"),
      },
    );

  return (
    <div className="split">
      <div className="col">
        <Card title="Placement" icon={ic(<Boxes className="i" />)}>
          <div className="setrow">
            <div className="grow">
              <b>Cluster</b>
              <p>Services in the cluster's environments can be placed here.</p>
            </div>
            <div className="row">
              {cluster ? (
                <Link to="/clusters/$clusterId" params={{ clusterId: cluster.id }} className="badge b-line" title={cluster.name}>
                  {cluster.name}
                </Link>
              ) : (
                <span className="faint sm">No cluster</span>
              )}
              <button type="button" className="btn sm" disabled={revoked} title={revoked ? "A revoked node can't change cluster" : undefined} onClick={() => setMoving(true)}>
                <ArrowRightLeft className="i" />
                Move…
              </button>
            </div>
          </div>
          <div className="setrow">
            <div className="grow">
              <b>Environment</b>
              <p>Optional: who may manage the node follows its environment.</p>
            </div>
            <div style={{ minWidth: 200 }}>
              <Select
                aria-label="Environment"
                value={n.environment_id ?? ""}
                disabled={assign.isPending}
                onChange={(e) =>
                  assign.mutate(
                    { id: n.id, cluster_id: n.cluster_id, environment_id: e.target.value || null },
                    { onSuccess: () => toast("Environment updated"), onError: (err) => toast(errorText(err), "error") },
                  )
                }
              >
                <option value="">None</option>
                {envs.map((e) => (
                  <option key={e.id} value={e.id}>
                    {e.name}
                  </option>
                ))}
              </Select>
            </div>
          </div>
        </Card>

        <SshAccess node={n} />
        <ContainerTelemetryPanel server={n.id} canEdit={canManage} />

        <NodeCommands node={n} />
        <Card title="Agent commands" icon={ic(<Radio className="i" />)} aside={<span className="xs faint">{online ? "Signed, replay-protected; results in seconds" : "The agent must be online"}</span>}>
          <div className="row wrap">
            <button type="button" className="btn sm" disabled={!online} title={offlineTitle} onClick={() => run({ type: "ping" }, "Ping")}>
              <Radio className="i" />
              Ping
            </button>
            <button type="button" className="btn sm" disabled={!online} title={offlineTitle} onClick={() => run({ type: "collect_facts" }, "Fact collection")}>
              <Cpu className="i" />
              Collect facts
            </button>
            <form
              className="row"
              onSubmit={(e) => {
                e.preventDefault();
                run({ type: "service_status", name: unit }, `Status of ${unit}`);
              }}
            >
              <Input aria-label="Service name" className="!w-40" value={unit} onChange={(e) => setUnit(e.target.value)} placeholder={n.os === "windows" ? "W3SVC" : "sshd"} pattern="[A-Za-z0-9@._:\-]+" required />
              <button type="submit" className="btn sm" disabled={!online} title={offlineTitle}>
                <Activity className="i" />
                Check status
              </button>
            </form>
          </div>
          {lastJob && (
            <div className="mt">
              <JobDetail id={lastJob} />
            </div>
          )}
        </Card>

        <Card title="System facts" icon={ic(<Cpu className="i" />)} aside={<span className="xs faint">{lastFacts ? `Collected ${ago(lastFacts.updated_at)}` : "Run Collect facts to fill this in"}</span>}>
          {facts ? (
            <dl className="dl">
              {Object.entries(facts).map(([k, v]) => (
                <div key={k} style={{ display: "contents" }}>
                  <dt>{k.replace(/_/g, " ")}</dt>
                  <dd className="mono sm">{typeof v === "object" ? JSON.stringify(v) : String(v ?? "—")}</dd>
                </div>
              ))}
            </dl>
          ) : (
            <p className="muted sm">No facts collected yet.</p>
          )}
        </Card>
      </div>

      <div className="col">
        <Card title="Identity" icon={ic(<Fingerprint className="i" />)}>
          <dl className="dl">
            <dt>Node id</dt>
            <dd>
              <Mono>{n.id}</Mono>
            </dd>
            <dt>Role</dt>
            <dd>{n.role === "control" ? "Control plane (hosts Forge)" : "Worker"}</dd>
            <dt>Heartbeat</dt>
            <dd title={n.last_seen_at ? time(n.last_seen_at) : undefined}>{n.last_seen_at ? ago(n.last_seen_at) : "—"}</dd>
            <dt>Enrolled</dt>
            <dd>{time(n.created_at)}</dd>
            <dt>Certificate</dt>
            <dd>{n.cert_serial ? <Mono>{n.cert_serial.slice(0, 16)}…</Mono> : "—"}</dd>
            <dt>Renews</dt>
            <dd>{n.cert_not_after ? `before ${time(n.cert_not_after)}` : "—"}</dd>
          </dl>
        </Card>

        <Card title="Recent jobs" icon={ic(<Boxes className="i" />)} flush>
          {nodeJobs.length === 0 ? (
            <p className="muted sm" style={{ padding: 14 }}>
              No jobs yet.
            </p>
          ) : (
            <table className="t dense">
              <tbody>
                {nodeJobs.slice(0, 10).map((j) => (
                  <tr key={j.id} className="click" tabIndex={0} onClick={() => setLastJob(j.id)} onKeyDown={(e) => e.key === "Enter" && setLastJob(j.id)}>
                    <td data-label="Job">
                      <span className="trunc sm" title={jobTitle(j, names)}>
                        {jobTitle(j, names)}
                      </span>
                    </td>
                    <td data-label="When" className="xs faint mono">{ago(j.created_at)}</td>
                    <td data-label="Status" className="r">
                      <StatusBadge status={j.status} />
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </Card>

        <Card title="Danger zone" icon={ic(<TriangleAlert className="i" />)}>
          <div className="setrow">
            <div className="grow">
              <b>Revoke</b>
              <p>Revokes the agent's certificate; the node stops receiving commands. It stays listed.</p>
            </div>
            <button type="button" className="btn danger sm" disabled={revoked} title={revoked ? "Already revoked" : undefined} onClick={() => setRevoking("revoke")}>
              <ShieldX className="i" />
              Revoke
            </button>
          </div>
          <div className="setrow">
            <div className="grow">
              <b>Remove</b>
              <p>Deletes the node and its data from Forge.</p>
            </div>
            <button type="button" className="btn danger sm" disabled={n.role === "control"} title={n.role === "control" ? "The control-plane node hosts Forge and can't be removed" : undefined} onClick={() => setRevoking("remove")}>
              <Trash2 className="i" />
              Remove
            </button>
          </div>
        </Card>
      </div>

      {moving && <MoveClusterDialog node={n} open onOpenChange={setMoving} />}
      {revoking === "revoke" && <RevokeNodeDialog node={n} open onOpenChange={(o) => !o && setRevoking(undefined)} />}
      {revoking === "remove" && <RevokeNodeDialog node={n} mode="remove" open onOpenChange={(o) => !o && setRevoking(undefined)} onRemoved={onRemoved} />}
    </div>
  );
}
