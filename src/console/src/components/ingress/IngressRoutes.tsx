import { Link } from "@tanstack/react-router";
import { Box, Eraser, Globe, Link2, Pencil, Plus, RefreshCw, Rocket, Route, Trash2, Undo2 } from "lucide-react";
import { useState } from "react";

import { useServers, useServices } from "../../api/hooks";
import {
  type Certificate,
  type RouteRule,
  type RuleKind,
  type Site,
  type Target,
  domainHref,
  ruleKindLabel,
  useDeleteSite,
  useRenewSite,
  useSiteRun,
} from "../../api/ingress";
import type { TrafficReport } from "../../api/traffic";
import { nodeName } from "../../api/types";
import { errorText, useToast } from "../../app/toast";
import { Confirm, RowMenu, type RowAction, ago, time } from "../ui";
import { type Column, DataTable } from "../ui/datatable";
import { FEmpty } from "../ui/forge";
import { CertChip, MaintenanceBadge, WholeUrlsBadge, logsWholeUrls } from "./EndpointParts";
import { shortId } from "../../lib/shortId";

/** One row of the routes table: the endpoint's default `/` route or one of its path rules. */
interface RouteRow {
  site: Site;
  /** -1 for the default route, else the index in `spec.rules`. */
  idx: number;
  path: string;
  kind: RuleKind;
  targets: Target[];
  standby: Target[];
  /** Raw `host:port` upstreams of rows saved without typed targets. */
  raw: string[];
  opts: string[];
}

type Pending = { site: Site; what: "remove" | "delete" };

const arr = <T,>(v: T[] | null | undefined): T[] => (Array.isArray(v) ? v : []);

/** The options a row shows as chips; empty means "—". */
function rowOpts(site: Site, r?: RouteRule): string[] {
  const s = site.config.spec;
  const o: string[] = [];
  const ws = r ? r.websockets : s.websockets;
  const proxy = r ? r.proxy : s.proxy;

  if (ws) o.push("websockets");
  if (proxy?.strip_prefix) o.push("strip prefix");
  if (proxy?.read_timeout_s && proxy.read_timeout_s !== 60) o.push(`timeout ${proxy.read_timeout_s}s`);

  if (!r) {
    if (s.gzip) o.push("gzip");
    if (s.cache) o.push("cache");
    if (s.rate_limit > 0) o.push(`${s.rate_limit} req/s limit`);
    if (s.access?.basic_auth?.users?.length) o.push("basic auth");
    if (s.custom.trim()) o.push("custom");
    if (s.headers) o.push("security headers");
    if (s.default_site) o.push("unknown names");
  } else {
    if (r.access) o.push(r.access.allow?.length || r.access.deny?.length ? "own addresses" : "open to everybody");
    if (r.rate_limit !== undefined) o.push(r.rate_limit ? `${r.rate_limit} req/s limit` : "no rate limit");
  }

  return o;
}

/** Rows of every endpoint on one controller: the default route first, then each path rule. */
function routeRows(sites: Site[]): RouteRow[] {
  return sites.flatMap((site) => {
    const s = site.config.spec;
    const def: RouteRow = {
      site,
      idx: -1,
      path: "/",
      kind: s.kind ?? "proxy",
      targets: arr(site.config.targets),
      standby: arr(site.config.standby_targets),
      raw: arr(s.upstreams),
      opts: rowOpts(site),
    };
    const rules = arr(s.rules).map(
      (r, idx): RouteRow => ({
        site,
        idx,
        path: r.path || "/",
        kind: r.kind ?? "proxy",
        targets: arr(r.targets),
        standby: arr(r.standby_targets),
        raw: arr(r.upstreams),
        opts: rowOpts(site, r),
      }),
    );

    return [def, ...rules];
  });
}

/** Requests per second an endpoint served over every edge in the last minute, or undefined without data. */
export function siteRps(site: Site, traffic: TrafficReport | undefined): number | undefined {
  if (!traffic) return undefined;
  const names = site.config.spec.domains;
  let req = 0;
  let seen = false;

  for (const e of site.config.edges) {
    const flows = traffic.edges[e]?.sites ?? {};

    for (const d of names) {
      const f = flows[d];

      if (f) {
        req += f.requests;
        seen = true;
      }
    }
  }

  return seen ? req / (traffic.window_secs || 60) : undefined;
}

const rpsText = (v: number | undefined) => (v === undefined ? "—" : v >= 100 ? v.toFixed(0) : v.toFixed(1));

/**
 * The routes of one ingress controller, grouped by hostname: one row per
 * path with what it proxies to. A row opens the route drawer; the row menu
 * applies, renews, clears the cache, removes from the edges or deletes.
 */
export function IngressRoutes({
  sites,
  pinned,
  certs,
  traffic,
  loading,
  error,
  onEdit,
  onNew,
  canAdd,
}: {
  sites: Site[];
  /** On a cluster: site id → the edges a node-placed route is assigned to; marked "<node> only". */
  pinned?: Record<string, string[]>;
  certs: Certificate[];
  traffic: TrafficReport | undefined;
  loading: boolean;
  error: unknown;
  onEdit: (s: Site) => void;
  onNew: () => void;
  canAdd: boolean;
}) {
  const toast = useToast();
  const nodes = useServers().data ?? [];
  const services = useServices().data ?? [];
  const run = useSiteRun();
  const renew = useRenewSite();
  const del = useDeleteSite();
  const [ui, setUi] = useState<{ pending?: Pending; busy?: string }>({});
  const patch = (p: Partial<typeof ui>) => setUi((u) => ({ ...u, ...p }));

  const host = (id: string) => {
    const n = nodes.find((x) => x.id === id);

    return n ? nodeName(n) : shortId(id);
  };
  const svc = (id: string) => services.find((a) => a.id === id);

  const edgeRun = (s: Site, action: "apply" | "remove" | "cache/clear") => {
    patch({ busy: s.id });
    run.mutate(
      { id: s.id, action },
      {
        onSuccess: (r) => {
          const failed = (r.edges ?? []).filter((e) => e.result?.status !== "succeeded");
          const verb = action === "apply" ? "Apply" : action === "remove" ? "Remove" : "Clearing the cache";

          if (failed.length) {
            toast(`${verb} failed on ${failed.map((x) => host(x.server_id)).join(", ")}: ${failed[0]?.result?.error ?? ""}`, "error");

            return;
          }

          const n = r.edges?.length ?? 0;
          const dns = (r.dns ?? []).filter((d) => d.status === "succeeded").length;
          const done = action === "apply" ? "Applied" : action === "remove" ? "Removed" : "Cache cleared";
          toast(`${done} on ${n} edge${n === 1 ? "" : "s"}${dns ? ` · ${dns} DNS records published` : ""}`);
        },
        onError: (e) => toast(errorText(e), "error"),
        onSettled: () => patch({ busy: undefined }),
      },
    );
  };

  const actionsFor = (s: Site): RowAction[] => {
    const busy = ui.busy === s.id;
    const why = busy ? "An action on this endpoint is running" : undefined;
    const applied = Object.values(s.edge_status).some((e) => e.status === "applied");

    return [
      { label: "Edit route", icon: Pencil, onSelect: () => onEdit(s) },
      {
        label: busy ? "Working…" : "Apply to edges",
        icon: Rocket,
        tone: "ok",
        disabled: busy || !s.config.edges.length,
        hint: why ?? (s.config.edges.length ? undefined : "No edges serve it yet"),
        onSelect: () => edgeRun(s, "apply"),
      },
      {
        label: "Renew certificate now",
        icon: RefreshCw,
        hidden: s.config.spec.tls !== "acme",
        disabled: busy || renew.isPending,
        hint: why,
        onSelect: () =>
          renew.mutate(s.id, {
            onSuccess: (r) => {
              const bad = Object.entries(r.certificates ?? {}).find(([, c]) => c?.renew_error);
              toast(bad ? `Renewal failed on ${host(bad[0])}: ${bad[1]?.renew_error}` : "Certificate renewed on every edge", bad ? "error" : "ok");
            },
            onError: (e) => toast(errorText(e), "error"),
          }),
      },
      { label: "Clear cache", icon: Eraser, hidden: !s.config.spec.cache, disabled: busy, hint: why, onSelect: () => edgeRun(s, "cache/clear") },
      {
        label: "Remove from edges",
        icon: Undo2,
        danger: true,
        disabled: busy || !applied,
        hint: why ?? (applied ? undefined : "Not applied anywhere"),
        onSelect: () => patch({ pending: { site: s, what: "remove" } }),
      },
      {
        label: "Delete",
        icon: Trash2,
        danger: true,
        disabled: busy || applied,
        hint: applied ? "Remove it from its edges first" : why,
        onSelect: () => patch({ pending: { site: s, what: "delete" } }),
      },
    ];
  };

  const chip = (t: Target, i: number, standby: boolean) => {
    const tail = standby ? <span className="badge b-line">standby</span> : null;

    if (t.kind === "app") {
      const a = svc(t.service_id);

      return (
        <Link key={i} to="/services/$serviceId" params={{ serviceId: t.service_id }} className="upc" title={`Service ${a?.name ?? t.service_id}`}>
          <Box />
          <b className="trunc" style={{ maxWidth: 160 }}>{a?.name ?? shortId(t.service_id)}</b>
          <span className="mono">:{t.port}</span>
          {tail}
        </Link>
      );
    }

    if (t.kind === "node")
      return (
        <Link key={i} to="/nodes/$nodeId" params={{ nodeId: t.server_id }} className="upc" title={`Node ${host(t.server_id)} port ${t.port}`}>
          <Link2 />
          <b className="trunc" style={{ maxWidth: 160 }}>{host(t.server_id)}</b>
          <span className="mono">:{t.port}</span>
          {tail}
        </Link>
      );

    const label = t.kind === "external" ? t.address : `${t.service ? `${t.service} · ` : ""}swarm:${t.port}`;

    return (
      <span key={i} className="upc raw" title={label}>
        <Link2 />
        <span className="mono trunc" style={{ maxWidth: 200 }}>{label}</span>
        {tail}
      </span>
    );
  };

  const target = (r: RouteRow) => {
    const s = r.idx < 0 ? r.site.config.spec : arr(r.site.config.spec.rules)[r.idx];

    if (r.kind === "redirect") return <span className="sm muted trunc" title={s?.redirect?.to}>→ {s?.redirect?.to || "—"} <span className="faint">({s?.redirect?.code ?? 301})</span></span>;
    if (r.kind === "static") return <span className="sm mono trunc" title={s?.static_root?.root}>{s?.static_root?.root || "—"}</span>;

    const chips = [...r.targets.map((t, i) => chip(t, i, false)), ...r.standby.map((t, i) => chip(t, 100 + i, true))];

    if (!chips.length && r.raw.length)
      return (
        <span className="row wrap" style={{ gap: 4 }}>
          {r.raw.map((a) => (
            <span key={a} className="upc raw"><Link2 /><span className="mono">{a}</span></span>
          ))}
        </span>
      );

    return chips.length ? <span className="row wrap" style={{ gap: 4 }}>{chips}</span> : <span className="faint">—</span>;
  };

  const edgeDots = (s: Site) => {
    const last = Math.max(0, ...Object.values(s.edge_status).map((e) => e.updated_at ?? 0));

    if (!s.config.edges.length) return <span className="xs faint" title="No edge serves this route yet">no edges</span>;

    return (
      <span className="row" style={{ gap: 4 }}>
        {s.config.edges.map((e) => {
          const st = s.edge_status[e];
          const warning = st?.warnings?.join(" · ");
          const tone = st?.status === "applied" ? (warning ? "t-warn" : "t-ok") : st?.status === "failed" ? "t-bad" : "";
          const label = `${host(e)}: ${st?.status ?? "not applied"}${st?.error ? ` · ${st.error}` : ""}${warning ? ` · ${warning}` : ""}`;

          return <span key={e} role="img" aria-label={label} title={label} className={`dot ${tone}`} />;
        })}
        {last > 0 && <span className="xs faint" title={time(last)}>{ago(last)}</span>}
      </span>
    );
  };

  const cols: Column<RouteRow>[] = [
    {
      id: "path",
      header: "Path",
      sort: (r) => r.path,
      cell: (r) => (
        <span className="row" style={{ gap: 6 }}>
          <span className="pathbadge mono">{r.path}</span>
          {r.kind !== "proxy" && <span className="badge b-line">{ruleKindLabel(r.kind)}</span>}
        </span>
      ),
    },
    { id: "to", header: "Proxies to", cell: target },
    {
      id: "opts",
      header: "Options",
      cell: (r) => (r.opts.length ? <span className="row wrap" style={{ gap: 4 }}>{r.opts.map((o) => <span key={o} className="badge b-line">{o}</span>)}</span> : <span className="faint">—</span>),
    },
    { id: "edges", header: "Edges", cell: (r) => (r.idx < 0 ? edgeDots(r.site) : null) },
    {
      id: "act",
      header: "",
      right: true,
      cell: (r) =>
        r.idx < 0 ? (
          <span className="row" style={{ gap: 2, justifyContent: "flex-end" }}>
            <button type="button" className="btn sm ghost" aria-label={`Edit ${r.site.name}`} title="Edit route" onClick={() => onEdit(r.site)}>
              <Pencil className="i" />
            </button>
            <RowMenu actions={actionsFor(r.site)} label={`Actions for ${r.site.name}`} />
          </span>
        ) : null,
    },
  ];

  const rows = routeRows(sites);

  return (
    <>
      <DataTable
        rows={rows}
        rowKey={(r) => `${r.site.id}:${r.idx}`}
        columns={cols}
        noun="path rules"
        placeholder="Search host, path, service…"
        text={(r) => [...r.site.config.spec.domains, r.site.name, r.path, ...r.raw, ...r.targets.map((t) => (t.kind === "app" ? (svc(t.service_id)?.name ?? "") : t.kind === "node" ? host(t.server_id) : t.kind === "external" ? t.address : (t.service ?? "")))].join(" ")}
        quick={{
          get: (r) => {
            const st = Object.values(r.site.edge_status);

            if (st.some((e) => e.status === "failed")) return "failed";

            return st.some((e) => e.status === "applied") ? "applied" : "not applied";
          },
        }}
        facets={[
          { label: "Answers with", get: (r) => ruleKindLabel(r.kind) },
          { label: "Placement", get: (r) => (pinned ? (pinned[r.site.id]?.length ? `${pinned[r.site.id]?.map(host).join(", ")} only` : "Whole cluster") : null) },
          { label: "Target", get: (r) => (r.targets[0]?.kind === "app" ? "Forge service" : r.targets[0] ? "Node or raw endpoint" : null) },
          { label: "TLS", get: (r) => (r.site.config.spec.tls === "off" ? "HTTP only" : r.site.config.spec.tls === "acme" ? "Let's Encrypt" : "Uploaded") },
        ]}
        groupBy={[
          {
            label: "Host",
            get: (r) => r.site.id,
            render: (_k, m) => {
              const s = m[0]?.site;
              const spec = s?.config.spec;
              const scheme = spec?.tls === "off" ? "http" : "https";
              const first = spec?.domains[0];
              const href = first ? domainHref(first, scheme) : undefined;

              return (
                <span className="row" style={{ gap: 6, minWidth: 0 }}>
                  <Globe className="i" />
                  {href ? (
                    <a href={href} target="_blank" rel="noreferrer" className="mono trunc" title={spec?.domains.join(", ")}>
                      {first}
                    </a>
                  ) : (
                    <span className="mono trunc" title={spec?.domains.join(", ")}>{first ?? s?.name ?? "—"}</span>
                  )}
                  {(spec?.domains.length ?? 0) > 1 && <span className="xs faint">+{(spec?.domains.length ?? 1) - 1}</span>}
                </span>
              );
            },
            aside: (_k, m) => {
              const s = m[0]?.site;

              if (!s) return null;
              const on = pinned?.[s.id];

              return (
                <span className="row" style={{ gap: 6 }}>
                  {on?.length ? (
                    <span className="badge b-warn trunc" style={{ maxWidth: 180 }} title={`Placed on ${on.map(host).join(", ")} only, not on the cluster: it won't follow the cluster to other edges`}>
                      {on.map(host).join(", ")} only
                    </span>
                  ) : null}
                  {s.config.spec.maintenance && <MaintenanceBadge />}
                  {logsWholeUrls(s) && <WholeUrlsBadge />}
                  <CertChip site={s} certs={certs} />
                  <span className="xs muted" title="Requests per second over every edge, last minute">{rpsText(siteRps(s, traffic))} req/s</span>
                </span>
              );
            },
          },
        ]}
        onRow={(r) => onEdit(r.site)}
        loading={loading}
        error={error}
        storageKey="forge.ingress.routes"
        actions={
          <button type="button" className="btn sm pri" onClick={onNew} disabled={!canAdd} title={canAdd ? "Add a hostname with its paths" : "Set up this ingress first"}>
            <Plus className="i" />
            <span>Route</span>
          </button>
        }
        empty={
          <FEmpty
            icon={<Route className="i" />}
            title="No routes on this ingress"
            action={
              <button type="button" className="btn pri" onClick={onNew} disabled={!canAdd}>
                <Plus className="i" />
                Add a route
              </button>
            }
          >
            A route is a hostname with paths; each path proxies to a service, a node port or a raw address.
          </FEmpty>
        }
      />
      {ui.pending && (
        <Confirm
          open
          onOpenChange={(o) => !o && patch({ pending: undefined })}
          title={ui.pending.what === "remove" ? `Take ${ui.pending.site.name} off its edges?` : `Delete ${ui.pending.site.name}?`}
          body={
            ui.pending.what === "remove" ? (
              <>
                Removes the Nginx config (after <span className="mono">nginx -t</span>) on {ui.pending.site.config.edges.map(host).join(", ") || "its edges"}.{" "}
                {ui.pending.site.config.spec.domains.join(", ")} stop answering there. DNS records are left as they are.
              </>
            ) : (
              "Deletes the saved route. It is not on any edge, so no traffic changes."
            )
          }
          confirmLabel={ui.pending.what === "remove" ? "Remove from edges" : "Delete"}
          onConfirm={() => {
            const p = ui.pending;
            patch({ pending: undefined });

            if (!p) return;

            if (p.what === "remove") {
              edgeRun(p.site, "remove");

              return;
            }

            del.mutate(p.site.id, {
              onSuccess: () => toast(`Route ${p.site.name} deleted`),
              onError: (e) => toast(errorText(e), "error"),
            });
          }}
        />
      )}
    </>
  );
}
