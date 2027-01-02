import { Link, useNavigate, useSearch } from "@tanstack/react-router";
import { Activity, CircleDashed, FileCode2, Globe, Lock, Network, Plus, RefreshCw, Route, Scale, Server, Settings2, Sparkles, Tag, Waypoints, X } from "lucide-react";
import { type CSSProperties, type ReactNode, useMemo, useState } from "react";

import { useClusters, useInstallations, useServers } from "../api/hooks";
import { MODES, type Site, useCertificates, useClusterLive, useClusterProfiles, useSitePreview, useSites } from "../api/ingress";
import { useTraffic } from "../api/traffic";
import { type Cluster, nodeName } from "../api/types";
import { useCrumbs } from "../app/crumbs";
import { readPref, writePref } from "../app/prefs";
import { MiniBars, SegBar } from "../components/charts/Mini";
import { CodeView } from "../components/CodeField";
import { Certificates } from "../components/ingress/Certificates";
import { type ClusterCtl, type Controller, buildControllers, edgeKey, pinnedTo, resolveSelection } from "../components/ingress/controllers";
import { formFromSite, toBody } from "../components/ingress/endpointForm";
import { Health } from "../components/ingress/Health";
import { IngressRoutes, siteRps } from "../components/ingress/IngressRoutes";
import { ProfileEditor } from "../components/ingress/ProfileEditor";
import { RouteDrawer } from "../components/ingress/RouteDrawer";
import { Routing } from "../components/ingress/Routing";
import { ClusterWizard } from "../components/setup/ClusterWizard";
import { bytesRate } from "../components/Traffic";
import { ErrorNote, Select, Skeleton } from "../components/ui";
import { FEmpty, Hint, Kpi, PageHead, Pop, StatusBadge, type TabDef, TabBar } from "../components/ui/forge";
import { CERT_SOON_DAYS, needsSomeone, siteCertificates } from "../lib/certificates";
import { shortId } from "../lib/shortId";

type Tab = "routes" | "upstreams" | "settings" | "health" | "certs" | "config";
const TAB_KEY = "forge.ingress.tab";
const SEL_KEY = "forge.ingress.cluster";
const TABS: Tab[] = ["routes", "upstreams", "settings", "health", "certs", "config"];
const NGINX = { "--c": "var(--color-ok)" } as CSSProperties;

/** Status of a controller for the rail dot and the header badge. */
function ctlStatus(c: Controller): { status: string; label: string } {
  if (c.kind === "cluster") {
    if (c.loading) return { status: "pending", label: "loading" };
    if (c.error) return { status: "failed", label: "unreachable" };
    if (!c.profile?.profile?.ingress) return { status: "draft", label: "not set up" };
    const edges = Object.values(c.profile.status?.edges ?? {});
    if (edges.some((e) => e.status === "failed")) return { status: "failed", label: "edge failed" };
    if (c.profile.status?.dirty) return { status: "warning", label: "unapplied changes" };

    return edges.length && edges.every((e) => e.status === "applied") ? { status: "running", label: "running" } : { status: "pending", label: "not applied" };
  }

  if (!c.sites.length) return { status: "draft", label: "no routes yet" };
  const st = c.sites.map((s) => s.edge_status[c.nodeId]?.status);
  if (st.some((s) => s === "failed")) return { status: "failed", label: "route failed" };

  return st.length && st.every((s) => s === "applied") ? { status: "running", label: "running" } : { status: "pending", label: "not applied" };
}

const dotTone = (s: string) => (s === "running" ? "t-ok" : s === "failed" ? "t-bad" : s === "warning" || s === "pending" ? "t-warn" : "");

/**
 * Ingress: controllers on the left (a cluster's Nginx edge group, or Nginx on
 * one node), the selected one's routes, upstreams, settings, health,
 * certificates and generated config on the right.
 */
export function Ingress() {
  useCrumbs([{ label: "Ingress" }]);
  const search = useSearch({ from: "/ingress" });
  const navigate = useNavigate();
  const clustersQ = useClusters();
  const sitesQ = useSites();
  const nodes = useServers().data ?? [];
  const certsQ = useCertificates();
  const installs = useInstallations().data;
  const traffic = useTraffic().data;
  const clusters = useMemo(() => clustersQ.data ?? [], [clustersQ.data]);
  const profiles = useClusterProfiles(clusters.map((c) => c.id));
  const sites = useMemo(() => sitesQ.data ?? [], [sitesQ.data]);
  const certs = certsQ.data ?? [];
  const [tab, setTabState] = useState<Tab>(() => {
    const t = readPref(TAB_KEY) as Tab | null;

    return t && TABS.includes(t) ? t : "routes";
  });
  const [drawer, setDrawer] = useState<{ site?: Site } | null>(null);
  const [wizard, setWizard] = useState(false);
  const setTab = (t: Tab) => {
    setTabState(t);
    writePref(TAB_KEY, t);
  };
  const host = (id: string) => {
    const n = nodes.find((x) => x.id === id);

    return n ? nodeName(n) : shortId(id);
  };

  // Controllers: one entry per Nginx installation. A cluster's edge nodes are part of its entry (their
  // node-placed routes listed there, pinned); other nodes with routes or with Nginx installed are
  // single nodes (an empty one takes its first route here); clusters without an ingress are listed
  // apart so they can be set up.
  const nginxNodes = (Array.isArray(installs) ? installs : []).filter((i) => i?.package === "nginx" && i.status === "installed").map((i) => i.server_id);
  const ctls = buildControllers(clusters, profiles, sites, host, nginxNodes);
  const controllers = ctls.all;
  const sel = resolveSelection(controllers, search.cluster) ?? resolveSelection(controllers, readPref(SEL_KEY));
  const cur = sel?.ctl ?? ctls.clusters.find((c) => c.profile?.profile?.ingress) ?? controllers[0];
  // The rail always shows the selection, also a cluster it would leave out.
  const unsetRail = ctls.unset.filter((c) => ctls.unsetShown.includes(c) || c === cur);
  // A `node:<id>` key for an edge merged into its cluster: show only the routes pinned to that edge.
  const focus = cur?.kind === "cluster" && sel?.ctl === cur ? sel.node : undefined;
  const curSites = cur?.kind === "cluster" && focus ? pinnedTo(cur, focus) : (cur?.sites ?? []);
  const select = (k: string) => {
    writePref(SEL_KEY, k);
    void navigate({ from: "/ingress", to: "/ingress", search: (s) => ({ ...s, cluster: k }), replace: true });
  };

  const clusterCur = cur?.kind === "cluster" ? cur : undefined;
  const ingress = clusterCur?.profile?.profile?.ingress;
  const live = useClusterLive(clusterCur?.cluster.id ?? "", !!ingress, tab === "upstreams" ? 10_000 : 30_000);
  const unset = clusters.filter((_c, i) => !profiles[i]?.isLoading && !profiles[i]?.data?.profile?.ingress);

  // Tabs depend on the controller: node controllers have no profile, upstream map or edge health.
  const tabs: TabDef<Tab>[] = [
    // A cluster without an ingress opens on its settings, where it is set up; Routes shows only if it already has some.
    ...(!clusterCur || ingress || clusterCur.loading || clusterCur.sites.length ? [{ id: "routes" as const, label: "Routes", icon: <Route className="i" />, count: curSites.length }] : []),
    ...(clusterCur && ingress ? [{ id: "upstreams" as const, label: "Upstreams", icon: <Scale className="i" /> }] : []),
    ...(clusterCur ? [{ id: "settings" as const, label: "Settings", icon: <Settings2 className="i" /> }] : []),
    ...(clusterCur && ingress ? [{ id: "health" as const, label: "Health", icon: <Activity className="i" /> }] : []),
    { id: "certs", label: "Certificates", icon: <Lock className="i" /> },
    { id: "config", label: "Nginx config", icon: <FileCode2 className="i" /> },
  ];
  const shown: Tab = tabs.some((t) => t.id === tab) ? tab : (tabs[0]?.id ?? "routes");


  // KPIs: the Ingresses number, the rail badge and the "Routes per ingress" bars count the same entries.
  const clusterCtls = ctls.clusters.length;
  const nodeCtls = ctls.nodes.length;
  const ingresses: Controller[] = [...ctls.clusters, ...ctls.nodes];
  const counting = clustersQ.isLoading || profiles.some((p) => p.isLoading);
  const rules = sites.reduce((a, s) => a + 1 + (s.config.spec.rules?.length ?? 0), 0);
  const tlsSites = sites.filter((s) => s.config.spec.tls !== "off");
  const troubled = certs.filter((c) => c.days_left <= CERT_SOON_DAYS).length + siteCertificates(sites, host).filter((c) => needsSomeone(c.state)).length;
  const totalRps = traffic && traffic.total.requests > 0 ? traffic.total.requests / (traffic.window_secs || 60) : undefined;

  const unread = Object.entries(traffic?.unread ?? {});
  const flow = traffic && totalRps !== undefined ? `↓ ${bytesRate(traffic.total.in_bps)} · ↑ ${bytesRate(traffic.total.out_bps)}` : undefined;

  const newRoute = () => setDrawer({});
  const placement =
    cur?.kind === "cluster" ? (focus ? { kind: "nodes" as const, server_ids: [focus] } : { kind: "cluster" as const, cluster_id: cur.cluster.id }) : { kind: "nodes" as const, server_ids: cur ? [cur.nodeId] : [] };
  const where = cur?.kind === "cluster" && focus ? host(focus) : (cur?.name ?? "");

  return (
    <>
      <PageHead
        title="Ingress"
        sub="Public entry points: which Nginx controller serves which hostname, and where each path goes."
        info={
          <>
            <p>
              An <b>ingress</b> is Nginx that Forge installs and configures: on a cluster&apos;s edge nodes (single edge, active-standby or active-active) or on a single node.
            </p>
            <p>
              A <b>route</b> is a hostname with path rules; each path proxies to Forge services (their healthy replicas), node ports or raw addresses.
            </p>
            <p>Forge writes the config, checks it with nginx -t and reloads without dropping connections.</p>
          </>
        }
        actions={
          <>
            <AddIngress unset={unset} onPick={(id) => { select(id); setTab("settings"); }} onWizard={() => setWizard(true)} />
            <button type="button" className="btn pri" onClick={newRoute} disabled={!cur || (!!clusterCur && !ingress)} title={!cur ? "Set up an ingress first" : clusterCur && !ingress ? "Set up this cluster's ingress first" : `Add a route to ${where}`}>
              <Plus className="i" />
              Route
            </button>
          </>
        }
      />

      <div className="grid g4 mb">
        <Kpi
          icon={<Globe className="i" />}
          label="Ingresses"
          value={counting ? "—" : ctls.count}
          sub={`${clusterCtls} cluster · ${nodeCtls} node`}
          art={clusterCtls + nodeCtls ? <SegBar parts={[{ v: clusterCtls, color: "teal", label: "cluster" }, { v: nodeCtls, color: "acc", label: "node" }]} /> : undefined}
        />
        <Kpi
          icon={<Route className="i" />}
          label="Routes"
          value={sitesQ.isLoading ? "—" : sites.length}
          sub={`${rules} path rule${rules === 1 ? "" : "s"}`}
          art={ingresses.length ? <MiniBars points={ingresses.map((c) => ({ v: c.sites.length, label: c.name }))} unit=" routes" caption="Routes per ingress" /> : undefined}
        />
        <Kpi
          icon={<Lock className="i" />}
          label="TLS"
          tone={troubled ? "warn" : undefined}
          value={sitesQ.isLoading ? "—" : <>{tlsSites.length}<span className="faint text-sm">/{sites.length}</span></>}
          sub={troubled ? `${troubled} certificate${troubled === 1 ? " needs" : "s need"} attention` : `${tlsSites.filter((s) => s.config.spec.tls === "acme").length} via Let's Encrypt`}
          art={certs.length ? <MiniBars points={certs.map((c) => ({ v: Math.max(0, c.days_left), label: c.name, color: c.days_left <= CERT_SOON_DAYS ? "warn" : "ok" }))} unit=" days left" caption="Days left per uploaded certificate" /> : undefined}
        />
        <Kpi
          icon={<Activity className="i" />}
          label="Requests / s"
          value={totalRps === undefined ? "—" : totalRps >= 100 ? totalRps.toFixed(0) : totalRps.toFixed(1)}
          tone={unread.length ? "warn" : undefined}
          sub={
            unread.length ? (
              <span title={unread.map(([id, why]) => `${host(id)}: ${why}`).join("\n")}>
                {unread.length} edge{unread.length === 1 ? " does" : "s do"} not report {unread.length === 1 ? "its" : "their"} traffic
              </span>
            ) : (
              (flow ?? "no traffic in the last minute")
            )
          }
        />
      </div>

      {clustersQ.error ? (
        <ErrorNote error={clustersQ.error} />
      ) : clustersQ.isLoading ? (
        <Skeleton />
      ) : !cur ? (
        <div className="card">
          <FEmpty
            icon={<Waypoints className="i" />}
            title="No ingress yet"
            action={
              <button type="button" className="btn pri" onClick={() => setWizard(true)}>
                <Sparkles className="i" />
                Set up a cluster
              </button>
            }
          >
            A cluster groups nodes that share a network and an ingress. The wizard sets up the members, the cluster network and the Nginx layout in one go. For a single machine, install{" "}
            <Link to="/app-store/$packageId" params={{ packageId: "nginx" }}>
              Nginx from the App Store
            </Link>
            .
          </FEmpty>
        </div>
      ) : (
        <div className="ing">
          <aside className="ing-list">
            <div className="card ingl">
              <div className="ingl-h">
                <b>Controllers</b>
                <span className="badge" title="Nginx installations: clusters with an ingress and single nodes">{ctls.count}</span>
                <span className="grow" />
              </div>
              <RailGroup title="Clusters" icon={<Network />} items={ctls.clusters} cur={cur} host={host} traffic={traffic} onPick={select} />
              <RailGroup title="Single nodes" icon={<Server />} items={ctls.nodes} cur={cur} host={host} traffic={traffic} onPick={select} />
              <RailGroup title="No ingress yet" icon={<CircleDashed />} items={unsetRail} cur={cur} host={host} traffic={traffic} onPick={select} />
            </div>
          </aside>

          <section className="ing-main">
            <Head ctl={cur} host={host} focus={focus} onFocus={(id) => select(id ? edgeKey(id) : cur.key)} outdated={shown === "settings" ? [] : Object.entries(live.data?.edges ?? {}).flatMap(([id, e]) => (e.state?.outdated ? [host(id)] : []))} liveFetching={live.isFetching} onRefresh={() => void live.refetch()} onSettings={clusterCur ? () => setTab("settings") : undefined} />
            <div>
              <TabBar tabs={tabs} value={shown} onChange={setTab} label="Ingress sections" />
              {shown === "routes" ? (
                <IngressRoutes sites={curSites} pinned={cur.kind === "cluster" ? cur.pinned : undefined} certs={certs} traffic={traffic} loading={sitesQ.isLoading} error={sitesQ.error} onEdit={(s) => setDrawer({ site: s })} onNew={newRoute} canAdd={!clusterCur || !!ingress} />
              ) : shown === "certs" ? (
                <Certificates clusterId={clusterCur?.cluster.id} />
              ) : shown === "config" ? (
                <ConfigTab sites={curSites} error={sitesQ.error} />
              ) : !clusterCur ? null : clusterCur.error ? (
                <ErrorNote error={clusterCur.error} />
              ) : !clusterCur.profile ? (
                <Skeleton />
              ) : shown === "settings" ? (
                <ProfileEditor key={clusterCur.cluster.id} clusterId={clusterCur.cluster.id} data={clusterCur.profile} live={live.data} />
              ) : shown === "upstreams" ? (
                <Routing clusterId={clusterCur.cluster.id} live={live.data} />
              ) : (
                <Health data={clusterCur.profile} live={live.data} clusterId={clusterCur.cluster.id} />
              )}
            </div>
          </section>
        </div>
      )}

      {drawer && cur && <RouteDrawer key={drawer.site?.id ?? "new"} site={drawer.site} placement={drawer.site?.config.placement ?? placement} where={where} onClose={() => setDrawer(null)} />}
      {wizard && <ClusterWizard open onOpenChange={setWizard} onDone={(id) => select(id)} />}
    </>
  );
}

/** "+ Ingress": set up a cluster that has none yet, or create a new cluster with the wizard. Only Nginx exists. */
function AddIngress({ unset, onPick, onWizard }: { unset: Cluster[]; onPick: (id: string) => void; onWizard: () => void }) {
  const [open, setOpen] = useState(false);

  return (
    <Pop
      align="end"
      width={280}
      open={open}
      onOpenChange={setOpen}
      trigger={
        <button type="button" className="btn">
          <Plus className="i" />
          Ingress
        </button>
      }
    >
      <div className="menu">
        {unset.map((c) => (
          <button key={c.id} type="button" onClick={() => { setOpen(false); onPick(c.id); }}>
            <Network className="i" />
            <span className="trunc">Set up Nginx on {c.name}</span>
          </button>
        ))}
        <button type="button" onClick={() => { setOpen(false); onWizard(); }}>
          <Sparkles className="i" />
          New cluster with an ingress…
        </button>
        <Link to="/app-store/$packageId" params={{ packageId: "nginx" }} onClick={() => setOpen(false)}>
          <Server className="i" />
          Nginx on a single node…
        </Link>
      </div>
      <div className="xs faint" style={{ padding: "0 12px 10px" }}>
        Forge drives Nginx: on a cluster&apos;s edge nodes, or on one node from the App Store.
      </div>
    </Pop>
  );
}

/** One group of the controllers rail. */
function RailGroup({ title, icon, items, cur, host, traffic, onPick }: { title: string; icon: ReactNode; items: Controller[]; cur: Controller; host: (id: string) => string; traffic: ReturnType<typeof useTraffic>["data"]; onPick: (k: string) => void }) {
  if (!items.length) return null;

  return (
    <>
      <div className="ingl-g">
        {icon}
        {title}
      </div>
      {items.map((c) => {
        const st = ctlStatus(c);
        const edges = c.kind === "cluster" ? (c.profile?.profile?.ingress?.edges ?? []).map((e) => host(e.server_id)) : [];
        const mode = c.kind === "cluster" ? MODES.find((m) => m.id === c.profile?.profile?.ingress?.mode) : undefined;
        const where = c.kind === "node" ? (c.memberOf ? `single node · ${c.memberOf.name}` : "single node") : edges.length ? edges.join(", ") : st.label;
        const rps = c.sites.reduce<number | undefined>((a, s) => {
          const v = siteRps(s, traffic);

          return v === undefined ? a : (a ?? 0) + v;
        }, undefined);

        return (
          <button key={c.key} type="button" className={`ingi ${c.key === cur.key ? "on" : ""}`} aria-current={c.key === cur.key ? "true" : undefined} onClick={() => onPick(c.key)}>
            <span className="ingi-t" style={NGINX} title="Nginx">N</span>
            <span className="ingi-m">
              <span className="ingi-n">
                <b className="trunc" title={c.name}>{c.name}</b>
                <span className={`dot ${dotTone(st.status)}`} title={st.label} />
              </span>
              <span className="ingi-s trunc" title={`Nginx · ${where}${mode ? ` · ${mode.title}` : ""}`}>
                Nginx · {where}
                {mode && mode.id !== "standalone" ? " · HA" : ""}
              </span>
            </span>
            <span className="ingi-r">
              <span className="ingi-c">
                {c.sites.length}
                <small>routes</small>
              </span>
              <span className="xs faint" title="Requests per second, last minute">{rps === undefined ? "—" : `${rps.toFixed(1)}/s`}</span>
            </span>
          </button>
        );
      })}
    </>
  );
}

/** Header card of the selected controller: name, status and facts (where, edges, VIPs, TLS). */
function Head({ ctl, host, focus, onFocus, outdated, liveFetching, onRefresh, onSettings }: { ctl: Controller; /** Edges where settings of an older version still act; the settings tab says so itself. */ outdated: string[]; host: (id: string) => string; focus?: string; onFocus: (node?: string) => void; liveFetching: boolean; onRefresh: () => void; onSettings?: () => void }) {
  const st = ctlStatus(ctl);
  const ing = ctl.kind === "cluster" ? ctl.profile?.profile?.ingress : undefined;
  const mode = MODES.find((m) => m.id === ing?.mode);
  const vips = ing?.vrrp?.vips ?? [];
  const tls = ctl.sites.filter((s) => s.config.spec.tls !== "off").length;
  const failed = ctl.kind === "cluster" ? Object.entries(ctl.profile?.status?.edges ?? {}).filter(([, e]) => e.status === "failed") : [];

  return (
    <div className="card ing-head">
      <div className="row wrap">
        <span className="eng" style={NGINX}>
          <b>N</b>Nginx
        </span>
        <b className="trunc" style={{ fontSize: 15, minWidth: 0 }} title={ctl.name}>{ctl.name}</b>
        <StatusBadge status={st.status} label={st.label} />
        <span className="grow" />
        {ctl.kind === "cluster" && ing && (
          <button type="button" className="btn sm" onClick={onRefresh} title="Refresh the live state of the edges">
            <RefreshCw className={`i ${liveFetching ? "animate-spin" : ""}`} />
            Refresh
          </button>
        )}
        {onSettings && (
          <button type="button" className="btn sm" onClick={onSettings}>
            <Settings2 className="i" />
            Settings
          </button>
        )}
      </div>
      <div className="ing-facts">
        {ctl.kind === "cluster" ? (
          <span>
            <Network />
            <Link to="/clusters/$clusterId" params={{ clusterId: ctl.cluster.id }}>{ctl.cluster.name}</Link>
          </span>
        ) : (
          <span>
            <Server />
            <Link to="/nodes/$nodeId" params={{ nodeId: ctl.nodeId }}>{ctl.name}</Link>
            {ctl.memberOf && (
              <span className="faint">
                {" "}· member of <Link to="/clusters/$clusterId" params={{ clusterId: ctl.memberOf.id }}>{ctl.memberOf.name}</Link>, which has no ingress
              </span>
            )}
          </span>
        )}
        {mode && (
          <span>
            <Tag />
            {mode.title}
          </span>
        )}
        {ing && ing.edges.length > 0 && (
          <span>
            <Server />
            {ing.edges.map((e, i) => (
              <span key={e.server_id}>
                {i > 0 && ", "}
                <Link to="/nodes/$nodeId" params={{ nodeId: e.server_id }}>{host(e.server_id)}</Link>
                {ing.mode === "active_standby" && <span className="faint"> ({e.role})</span>}
              </span>
            ))}
          </span>
        )}
        {vips.length > 0 && (
          <span className="mono" title="Virtual IPs held by the active edge">
            VIP {vips.join(", ")}
          </span>
        )}
        <span>
          <Lock />
          {tls}/{ctl.sites.length} with TLS
        </span>
      </div>
      {ctl.kind === "cluster" && !ctl.loading && !ing && !ctl.error && <Hint>This cluster has no ingress yet. Choose its edge nodes and layout in Settings, then apply.</Hint>}
      {ctl.kind === "cluster" && <PinnedNote ctl={ctl} host={host} focus={focus} onFocus={onFocus} />}
      {outdated.length > 0 && (
        <Hint tone="warn">
          On {outdated.join(", ")}, the settings of an older version still act on every site of the node. Apply the profile again under{" "}
          <button type="button" className="text-accent hover:underline" onClick={onSettings}>
            Settings
          </button>
          .
        </Hint>
      )}
      {failed.length > 0 && (
        <Hint tone="bad">
          Applying the profile failed on {failed.map(([id]) => host(id)).join(", ")}: {failed[0]?.[1].error ?? "see Health"}
        </Hint>
      )}
    </div>
  );
}

/**
 * Routes placed on one of the cluster's edges by node placement: say they stay
 * on that edge, and filter the routes to one edge (the `node:<id>` selection).
 */
function PinnedNote({ ctl, host, focus, onFocus }: { ctl: ClusterCtl; host: (id: string) => string; focus?: string; onFocus: (node?: string) => void }) {
  const per = new Map<string, number>();

  for (const on of Object.values(ctl.pinned)) for (const id of on) per.set(id, (per.get(id) ?? 0) + 1);
  if (!per.size) return null;

  const n = Object.keys(ctl.pinned).length;

  return (
    <Hint>
      <span className="row wrap" style={{ gap: 6 }}>
        <span>
          {n} route{n === 1 ? " is" : "s are"} placed on single edges, not on the cluster: {n === 1 ? "it stays" : "they stay"} there and won&apos;t follow the cluster to other edges.
        </span>
        {[...per].map(([id, count]) => (
          <button key={id} type="button" className={`badge ${focus === id ? "b-acc" : "b-line"}`} aria-pressed={focus === id} onClick={() => onFocus(focus === id ? undefined : id)} title={focus === id ? "Show every route of the cluster" : `Show only the routes assigned to ${host(id)}`}>
            {host(id)} only · {count}
          </button>
        ))}
        {focus && (
          <button type="button" className="btn sm ghost" onClick={() => onFocus(undefined)}>
            <X className="i" />
            Show all
          </button>
        )}
      </span>
    </Hint>
  );
}

/** The generated Nginx config of one route, read-only. */
function ConfigTab({ sites, error }: { sites: Site[]; error: unknown }) {
  const [pick, setPick] = useState<string>();
  const site = sites.find((s) => s.id === pick) ?? sites[0];
  const body = useMemo(() => (site ? toBody(formFromSite(site)) : undefined), [site]);
  const preview = useSitePreview(body);
  const text = preview.data?.config ?? preview.data?.https ?? preview.data?.http ?? "";

  if (error) return <ErrorNote error={error} />;
  if (!site)
    return (
      <div className="card">
        <FEmpty icon={<FileCode2 className="i" />} title="Nothing generated yet">
          Add a route; Forge renders its Nginx server block here.
        </FEmpty>
      </div>
    );

  return (
    <div className="col" style={{ gap: 10 }}>
      <div className="row wrap" style={{ gap: 8 }}>
        <div style={{ width: 280, maxWidth: "100%" }}>
          <Select aria-label="Route" value={site.id} onChange={(e) => setPick(e.target.value)}>
            {sites.map((s) => (
              <option key={s.id} value={s.id}>
                {s.config.spec.domains[0] ?? s.name}
              </option>
            ))}
          </Select>
        </div>
        <span className="grow sm muted">Generated from the route; read-only. Forge checks it with nginx -t before every reload.</span>
        <Link to="/ingress/endpoints/$siteId" params={{ siteId: site.id }} className="btn sm">
          Advanced editor
        </Link>
      </div>
      {preview.error ? <ErrorNote error={preview.error} /> : preview.isLoading ? <Skeleton /> : <CodeView value={text || "# no config"} lang="nginx" minLines={12} maxLines={40} aria-label={`Nginx config of ${site.name}`} />}
    </div>
  );
}
