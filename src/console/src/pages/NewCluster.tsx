// Redesign page (design/plans/mockups/new-cluster.html): create a cluster —
// name and region, scheduling mode, member nodes and the cluster network — on
// one page with a sticky summary. Node groups and cluster.yml are not built.
import { Link, useNavigate } from "@tanstack/react-router";
import { CheckCircle2, CircleDashed, Container, Loader2, Network, Server, XCircle } from "lucide-react";
import { useState } from "react";

import { useServers } from "../api/hooks";
import { setupSteps, useCreateClusterSetup, type ClusterSetup, type SetupStep } from "../api/infra";
import { nodeName } from "../api/types";
import { useCrumbs } from "../app/crumbs";
import { errorText, useToast } from "../app/toast";
import { blankFabric, FabricForm, type FabricSpec } from "../components/fabric/FabricForm";
import { validSubnet } from "../components/fabric/subnet";
import { ModeBadge, nodeOs } from "../components/infra/parts";
import { Input, TextArea } from "../components/ui";
import { Card, Hint, PageHead, StatusBadge } from "../components/ui/forge";
import { ModeGuide } from "./Clusters";

interface Form {
  name: string;
  region: string;
  description: string;
  mode: ClusterSetup["mode"];
  members: string[];
  network: boolean;
  fabric: FabricSpec;
}

const NAME_RE = /^[A-Za-z0-9][A-Za-z0-9 ._-]{0,62}$/;

/** The New cluster page. */
export function NewCluster() {
  useCrumbs([{ label: "Clusters", to: "/clusters" }, { label: "New cluster" }]);
  const navigate = useNavigate();
  const toast = useToast();
  const nodesQ = useServers();
  const create = useCreateClusterSetup();
  const [f, setF] = useState<Form>({ name: "", region: "", description: "", mode: "default", members: [], network: true, fabric: blankFabric() });
  const [log, setLog] = useState<SetupStep[]>([]);
  const [createdId, setCreatedId] = useState<string>();
  const set = (p: Partial<Form>) => setF((cur) => ({ ...cur, ...p }));

  const free = (nodesQ.data ?? []).filter((n) => !n.cluster_id && n.role !== "control" && n.status !== "revoked");
  const picked = free.filter((n) => f.members.includes(n.id));
  const setup: ClusterSetup = {
    name: f.name,
    description: f.description,
    region: f.region,
    mode: f.mode,
    members: picked.map((n) => ({ id: n.id, name: nodeName(n), environment_id: n.environment_id ?? null })),
    fabric: f.network ? f.fabric : null,
  };
  const nameOk = NAME_RE.test(f.name.trim());
  const netOk = !f.network || (validSubnet(f.fabric.subnet) && !!f.fabric.domain);
  const busy = create.isPending;
  const started = busy || !!createdId;
  const blocked = !nameOk ? "Give the cluster a name" : !netOk ? "Finish the cluster network, or turn it off" : undefined;

  const submit = () => {
    const labels = setupSteps(setup);
    const entries: SetupStep[] = labels.map((label) => ({ label, state: "todo" }));
    setLog([...entries]);
    create.mutate(
      {
        setup,
        onStep: (i, state, error) => {
          entries[i] = { ...entries[i]!, state, error };
          setLog([...entries]);
        },
      },
      {
        onSuccess: (id) => {
          setCreatedId(id);
          const failed = entries.filter((e) => e.state === "fail").length;
          toast(failed ? `Cluster created; ${failed} step${failed === 1 ? "" : "s"} failed` : `Cluster “${setup.name.trim()}” created`, failed ? "error" : undefined);
          if (!failed) void navigate({ to: "/clusters/$clusterId", params: { clusterId: id } });
        },
        onError: (e) => toast(errorText(e), "error"),
      },
    );
  };

  return (
    <>
      <PageHead title="New cluster" sub="Name it, choose how services are scheduled, then add nodes and the cluster network." info={<ModeGuide />} />
      <div className="split">
        <div className="col">
          <Card title="1. Name">
            <div className="grid g2">
              <div className="field">
                <label htmlFor="nc-name">Cluster name</label>
                <Input id="nc-name" autoFocus maxLength={63} value={f.name} disabled={started} onChange={(e) => set({ name: e.target.value })} placeholder="prod-eu" />
                {f.name && !nameOk && <span className="help t-bad">Letters, digits, spaces and . _ - (up to 63).</span>}
              </div>
              <div className="field">
                <label htmlFor="nc-region">Region / site</label>
                <Input id="nc-region" maxLength={63} value={f.region} disabled={started} onChange={(e) => set({ region: e.target.value })} placeholder="eu-west" />
              </div>
            </div>
            <div className="field mt">
              <label htmlFor="nc-desc">Description</label>
              <TextArea id="nc-desc" rows={2} maxLength={500} value={f.description} disabled={started} onChange={(e) => set({ description: e.target.value })} className="font-sans text-sm-dense" />
            </div>
          </Card>

          <Card title="2. Scheduling mode">
            <div className="grid g2" role="radiogroup" aria-label="Scheduling mode">
              <button type="button" role="radio" aria-checked={f.mode === "default"} disabled={started} className={`pick text-left ${f.mode === "default" ? "on" : ""}`} onClick={() => set({ mode: "default" })}>
                <div className="tile" style={{ ["--c" as string]: "var(--color-teal)" }}>
                  <Server className="i" />
                </div>
                <div>
                  <b>Native</b> <span className="badge b-teal">recommended</span>
                  <p>Forge schedules everything through its agents. No Swarm needed.</p>
                  <ul>
                    <li>Containers via docker, Linux daemons and Windows services</li>
                    <li>Windows and Linux nodes in one cluster</li>
                    <li>Placement by tags, drain and failover of movable services</li>
                    <li>While empty, can be converted to Swarm later</li>
                  </ul>
                </div>
              </button>
              <button type="button" role="radio" aria-checked={f.mode === "swarm"} disabled={started} className={`pick text-left ${f.mode === "swarm" ? "on" : ""}`} onClick={() => set({ mode: "swarm" })}>
                <div className="tile">
                  <Container className="i" />
                </div>
                <div>
                  <b>Swarm</b>
                  <p>Forge sets up Docker Swarm; Docker schedules the container services.</p>
                  <ul>
                    <li>Run with docker service; overlay networks and routing mesh</li>
                    <li>Needs 1, 3 or 5 managers</li>
                    <li>Linux nodes with Docker only</li>
                    <li className="t-bad">Can't be converted back to native</li>
                  </ul>
                </div>
              </button>
            </div>
          </Card>

          <Card title="3. Nodes" aside={<span className="xs faint">{picked.length} of {free.length} picked</span>}>
            <Hint>Pick enrolled nodes that are in no cluster yet, or add nodes after creating the cluster. The control-plane node takes part in every cluster.</Hint>
            {f.mode === "swarm" && (
              <div className="mt">
                <Hint tone="warn">After creating the cluster, create the swarm from its Swarm tab and pick the managers there (1, 3 or 5, so a majority survives a failure).</Hint>
              </div>
            )}
            {nodesQ.isLoading ? (
              <p className="sm muted mt">Loading nodes…</p>
            ) : free.length === 0 ? (
              <p className="sm muted mt">
                No free nodes. <Link to="/nodes/add">Add a node</Link> after the cluster exists, or move one from another cluster.
              </p>
            ) : (
              <div className="grid g2 mt">
                {free.map((n) => {
                  const on = f.members.includes(n.id);
                  return (
                    <button
                      key={n.id}
                      type="button"
                      role="checkbox"
                      aria-checked={on}
                      disabled={started}
                      className={`pick text-left ${on ? "on" : ""}`}
                      onClick={() => set({ members: on ? f.members.filter((x) => x !== n.id) : [...f.members, n.id] })}
                    >
                      <Server className="i faint" />
                      <div className="grow">
                        <div className="row">
                          <b className="trunc" title={nodeName(n)}>
                            {nodeName(n)}
                          </b>
                          <StatusBadge status={n.status} />
                        </div>
                        <p className="trunc">{nodeOs(n)} · {n.arch}</p>
                      </div>
                    </button>
                  );
                })}
              </div>
            )}
          </Card>

          <Card
            title="4. Cluster network"
            aside={
              <button type="button" role="switch" aria-checked={f.network} aria-label="Create the cluster network" disabled={started} className={`switch ${f.network ? "on" : ""}`} onClick={() => set({ network: !f.network })} />
            }
          >
            {f.network ? (
              <>
                <p className="sm muted" style={{ marginTop: 0 }}>
                  forge-mesh: an encrypted WireGuard network between the cluster's nodes, with a subnet for nodes and services and an internal domain.
                </p>
                <FabricForm value={f.fabric} onChange={(fabric) => set({ fabric })} clusterName={f.name.trim() || "cluster"} />
              </>
            ) : (
              <p className="sm muted" style={{ margin: 0 }}>
                No cluster network for now. Set it up later from the cluster's Networking tab.
              </p>
            )}
          </Card>
        </div>

        <div className="col" style={{ position: "sticky", top: 76 }}>
          <Card title="Summary">
            <dl className="dl">
              <dt>Name</dt>
              <dd className="trunc">{f.name.trim() || <span className="faint">—</span>}</dd>
              <dt>Mode</dt>
              <dd>
                <ModeBadge mode={f.mode} />
              </dd>
              <dt>Scheduler</dt>
              <dd>{f.mode === "swarm" ? "Docker Swarm" : "Forge"}</dd>
              <dt>Region</dt>
              <dd>{f.region.trim() || <span className="faint">—</span>}</dd>
              <dt>Nodes</dt>
              <dd>{picked.length ? picked.map((n) => nodeName(n)).join(", ") : <span className="faint">none yet</span>}</dd>
              <dt>Network</dt>
              <dd className="mono sm">{f.network ? f.fabric.subnet || "—" : "off"}</dd>
            </dl>
            <div className="mt">
              <div className="xs muted" style={{ fontWeight: 600, marginBottom: 6 }}>
                {log.length ? "Progress" : "What happens"}
              </div>
              <ol className="col" style={{ gap: 4, margin: 0, padding: 0, listStyle: "none" }}>
                {(log.length ? log : setupSteps(setup).map((label): SetupStep => ({ label, state: "todo" }))).map((s, i) => (
                  <li key={`${i}-${s.label}`} className="row sm" style={{ alignItems: "flex-start" }}>
                    {s.state === "ok" ? (
                      <CheckCircle2 className="i t-ok" aria-label="Done" />
                    ) : s.state === "fail" ? (
                      <XCircle className="i t-bad" aria-label="Failed" />
                    ) : s.state === "run" ? (
                      <Loader2 className="i animate-spin" aria-label="Running" />
                    ) : (
                      <CircleDashed className="i faint" aria-hidden />
                    )}
                    <div className="grow">
                      <div>{s.label}</div>
                      {s.error && <div className="xs t-bad">{s.error}</div>}
                    </div>
                  </li>
                ))}
              </ol>
            </div>
            <div className="row mt">
              {createdId ? (
                <Link to="/clusters/$clusterId" params={{ clusterId: createdId }} className="btn pri grow">
                  <Network className="i" />
                  Open the cluster
                </Link>
              ) : (
                <>
                  <Link to="/clusters" className="btn grow">
                    Cancel
                  </Link>
                  <button type="button" className="btn pri grow" disabled={!!blocked || busy} title={blocked} onClick={submit}>
                    {busy && <Loader2 className="i animate-spin" />}
                    Create cluster
                  </button>
                </>
              )}
            </div>
            {createdId && log.some((s) => s.state === "fail") && <p className="xs muted mt">Redo the failed steps from the cluster page (Settings, Nodes or Networking).</p>}
          </Card>
        </div>
      </div>
    </>
  );
}
