// Redesign page (design/plans/mockups/clusters.html): every cluster as a card
// (or a table), with its mode, counts and its node groups (the `group:` node
// tag) with a health dot per node.
import { Link, useNavigate, useSearch } from "@tanstack/react-router";
import { LayoutGrid, List, MapPin, Network, Plus } from "lucide-react";

import { useAllEnvironments, useClusters, useServers } from "../api/hooks";
import { nodeName, type Cluster, type Server } from "../api/types";
import { useCrumbs } from "../app/crumbs";
import type { ClustersSearch } from "../app/router";
import { GroupChip, groupNodes, groupPalette, groupSource } from "../components/cluster/groups";
import { ClusterBadge } from "../components/ClusterBadge";
import { ModeBadge, schedulerOf } from "../components/infra/parts";
import { ErrorNote, Skeleton } from "../components/ui";
import { DataTable } from "../components/ui/datatable";
import { Card, FEmpty, PageHead, StatusBadge } from "../components/ui/forge";

type Health = "healthy" | "degraded" | "empty";
const healthOf = (c: Cluster): Health => (!c.node_count ? "empty" : (c.nodes_online ?? 0) >= c.node_count ? "healthy" : "degraded");
const dotTone = (n: Server) => (n.status === "online" ? (n.drained ? "t-warn" : "t-ok") : n.status === "offline" ? "t-bad" : "");

/** The Native vs Swarm guide, shared by the header tip and the empty state. */
export function ModeGuide() {
  return (
    <>
      <p>
        <b>Native</b>: Forge runs each service on the nodes it picks, through the agent (<code>docker run</code>, systemd or the Windows service manager).
      </p>
      <p>
        <b>Swarm</b>: Forge sets up Docker Swarm, and Docker schedules container services with <code>docker service</code>. Linux and Docker only.
      </p>
      <p>An empty native cluster can be converted to Swarm from its Migrate tab.</p>
    </>
  );
}

/** Clusters as cards or a table; `?view=list` switches, `?q=` searches (list). */
export function Clusters() {
  useCrumbs([{ label: "Clusters" }]);
  const navigate = useNavigate();
  const search = useSearch({ from: "/clusters" });
  const patch = (p: Partial<ClustersSearch>) => void navigate({ from: "/clusters", to: "/clusters", search: (s) => ({ ...s, ...p }), replace: true });
  const clustersQ = useClusters();
  const envs = useAllEnvironments().data ?? [];
  const nodes = (useServers().data ?? []).filter((n) => n.status !== "revoked");
  const all = clustersQ.data ?? [];
  const view = search.view === "list" ? "list" : "cards";
  const envCount = (c: Cluster) => c.environment_count ?? envs.filter((e) => e.cluster_id === c.id).length;
  const members = (c: Cluster) => nodes.filter((n) => n.cluster_id === c.id);
  const palette = groupPalette(nodes);
  const groupsOf = (c: Cluster) => groupNodes(members(c), palette);
  const nodeLine = (c: Cluster) => (c.node_count ? `${c.nodes_online ?? 0}/${c.node_count}` : "—");

  const newBtn = (
    <Link to="/clusters/new" className="btn pri">
      <Plus className="i" />
      New cluster
    </Link>
  );

  return (
    <>
      <PageHead
        title="Clusters"
        sub="Named sets of nodes. Each environment targets one cluster; permissions can be granted per cluster."
        info={<ModeGuide />}
        actions={
          <>
            <div className="seg" role="group" aria-label="Layout">
              <button type="button" className={view === "cards" ? "on" : ""} aria-pressed={view === "cards"} onClick={() => patch({ view: undefined })}>
                <LayoutGrid className="i" />
                Cards
              </button>
              <button type="button" className={view === "list" ? "on" : ""} aria-pressed={view === "list"} onClick={() => patch({ view: "list" })}>
                <List className="i" />
                List
              </button>
            </div>
            {newBtn}
          </>
        }
      />
      {clustersQ.error ? (
        <ErrorNote error={clustersQ.error} />
      ) : clustersQ.isLoading ? (
        <Skeleton rows={4} />
      ) : all.length === 0 ? (
        <Card>
          <FEmpty icon={<Network className="i" />} title="No clusters yet" action={newBtn}>
            <div style={{ maxWidth: 520, margin: "0 auto", textAlign: "left" }}>
              <ModeGuide />
            </div>
          </FEmpty>
        </Card>
      ) : view === "cards" ? (
        <div className="grid gauto">
          {all.map((c) => {
            const ns = members(c);
            return (
              <Link key={c.id} to="/clusters/$clusterId" params={{ clusterId: c.id }} className="card click" style={{ color: "inherit", textDecoration: "none" }}>
                <div className="hd">
                  <ClusterBadge c={c} size={26} />
                  <b className="trunc" title={c.name}>
                    {c.name}
                  </b>
                  <div className="r">
                    <ModeBadge mode={c.mode} />
                  </div>
                </div>
                <div className="bd">
                  <p className="sm muted trunc" style={{ marginTop: 0 }} title={c.description || undefined}>
                    {c.description || "No description"}
                  </p>
                  <div className="grid g3" style={{ textAlign: "center" }}>
                    <div>
                      <div className="mono" style={{ fontSize: 18, fontWeight: 700 }}>
                        {nodeLine(c)}
                      </div>
                      <div className="xs faint">nodes online</div>
                    </div>
                    <div>
                      <div className="mono" style={{ fontSize: 18, fontWeight: 700 }}>
                        {envCount(c)}
                      </div>
                      <div className="xs faint">environments</div>
                    </div>
                    <div>
                      <div className="mono" style={{ fontSize: 18, fontWeight: 700 }}>
                        {c.service_count ?? "—"}
                      </div>
                      <div className="xs faint">services</div>
                    </div>
                  </div>
                  <div className="col mt" style={{ gap: 6 }} aria-label="Node groups and node health">
                    {ns.length ? (
                      groupsOf(c).map((g) => (
                        <div key={g.key} className="row sm" style={{ minWidth: 0 }}>
                          <GroupChip group={g} />
                          <span className="grow faint xs trunc" title={groupSource(g)}>
                            {g.nodes.length} node{g.nodes.length === 1 ? "" : "s"}
                          </span>
                          <span className="row wrap" style={{ gap: 4, justifyContent: "flex-end" }}>
                            {g.nodes.map((n) => (
                              <span key={n.id} className={`dot ${dotTone(n)}`} title={`${nodeName(n)} · ${n.drained ? "drained" : n.status}`} />
                            ))}
                          </span>
                        </div>
                      ))
                    ) : (
                      <span className="xs faint">No nodes yet</span>
                    )}
                  </div>
                </div>
                <div className="pager">
                  <span className="sm muted">{schedulerOf(c.mode)}</span>
                  <span className="grow" />
                  {c.region && (
                    <span className="xs muted row" title="Region">
                      <MapPin className="i" />
                      {c.region}
                    </span>
                  )}
                </div>
              </Link>
            );
          })}
        </div>
      ) : (
        <DataTable
          rows={all}
          rowKey={(c) => c.id}
          noun="clusters"
          storageKey="clusters"
          text={(c) => `${c.name} ${c.description} ${c.region ?? ""}`}
          placeholder="Search clusters…"
          initialQuery={search.q}
          onQueryChange={(q) => patch({ q: q || undefined })}
          quick={{ get: healthOf }}
          facets={[
            { label: "Mode", get: (c) => (c.mode === "swarm" ? "Swarm" : "Native") },
            { label: "Region", get: (c) => c.region ?? "—" },
          ]}
          onRow={(c) => void navigate({ to: "/clusters/$clusterId", params: { clusterId: c.id } })}
          columns={[
            {
              id: "name",
              header: "Cluster",
              sort: (c) => c.name.toLowerCase(),
              cell: (c) => (
                <Link to="/clusters/$clusterId" params={{ clusterId: c.id }} className="row nm">
                  <ClusterBadge c={c} size={22} />
                  <span className="trunc" title={c.name}>
                    {c.name}
                  </span>
                </Link>
              ),
            },
            { id: "mode", header: "Mode", sort: (c) => c.mode ?? "", cell: (c) => <ModeBadge mode={c.mode} /> },
            { id: "health", header: "Health", sort: healthOf, cell: (c) => <StatusBadge status={healthOf(c)} tone={healthOf(c) === "empty" ? "" : undefined} /> },
            {
              id: "nodes",
              header: "Nodes",
              right: true,
              sort: (c) => c.node_count ?? 0,
              cell: (c) => (
                <Link to="/nodes" search={{ cluster: c.id }} className="mono" title="Open this cluster's nodes">
                  {nodeLine(c)}
                </Link>
              ),
            },
            {
              id: "groups",
              header: "Groups",
              cell: (c) => {
                const gs = groupsOf(c).filter((g) => !g.ungrouped);
                return gs.length ? (
                  <span className="row wrap" style={{ gap: 4 }}>
                    {gs.map((g) => (
                      <GroupChip key={g.key} group={g} />
                    ))}
                  </span>
                ) : (
                  <span className="faint">—</span>
                );
              },
            },
            { id: "envs", header: "Environments", right: true, sort: envCount, cell: (c) => envCount(c) },
            { id: "services", header: "Services", right: true, sort: (c) => c.service_count ?? -1, cell: (c) => c.service_count ?? <span className="faint">—</span> },
            { id: "region", header: "Region", sort: (c) => c.region ?? "", cell: (c) => c.region ?? <span className="faint">—</span> },
            { id: "desc", header: "Description", hidden: true, cell: (c) => <span className="sm muted trunc" title={c.description}>{c.description || "—"}</span> },
          ]}
        />
      )}
    </>
  );
}
