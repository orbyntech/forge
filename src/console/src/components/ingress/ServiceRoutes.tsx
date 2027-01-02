import { Link } from "@tanstack/react-router";
import { ArrowRight, ExternalLink, Globe, Lock, Waypoints } from "lucide-react";

import { type AppRoute, appRoutes, domainHref } from "../../api/ingress";
import type { Service } from "../../api/types";
import { ErrorNote, Skeleton } from "../ui";
import { Card, Pill } from "../ui/forge";
import { MaintenanceBadge } from "./EndpointParts";
import { fanOut, sitesForApp, useSites } from "./sites";
import { balanceLabel, type Site } from "./types";

/** The Ingress page that owns `site`: the cluster's when it is linked, else the workspace one. */
export function IngressLink({ site, children, className = "" }: { site: Site; children: React.ReactNode; className?: string }) {
  const cid = site.config.cluster_id;
  return cid ? (
    <Link to="/ingress" search={{ cluster: cid }} className={className} title="Open the cluster's Ingress page">
      {children}
    </Link>
  ) : (
    <Link to="/ingress" className={className} title="Open Ingress">
      {children}
    </Link>
  );
}

const count = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;

/** `/api` as a visitor types it; exact and regular-expression matches say so. */
function PathChip({ r }: { r: AppRoute }) {
  const kind = r.match === "exact" ? "Only this exact path" : r.match === "regex" ? "Paths that match this expression" : r.path === "/" ? "Every path no other rule takes" : "This path and everything under it";
  return (
    <span className="max-w-60 truncate rounded bg-panel-2 px-1.5 py-0.5 font-mono text-2xs" title={kind}>
      {r.match === "exact" ? "= " : r.match === "regex" ? "~ " : ""}
      {r.path}
    </span>
  );
}

function RouteRow({ site, routes, fan, several }: { site: Site; routes: AppRoute[]; fan: string; /** Two or more replicas: balancing matters. */ several: boolean }) {
  const spec = site.config.spec;
  const first = spec.domains[0];
  const secure = spec.tls !== "off";
  const href = first ? domainHref(first, secure ? "https" : "http") : undefined;
  const edges = site.config.edges.length;
  return (
    <li className="grid gap-x-6 gap-y-2 px-4 py-3 md:grid-cols-[minmax(0,1fr)_minmax(0,1.2fr)_11rem] md:items-start">
      <div className="min-w-0">
        <div className="flex min-w-0 items-center gap-1.5 text-sm-dense font-medium">
          {secure ? <Lock className="size-3.5 shrink-0 text-ok" aria-label="HTTPS" /> : <Globe className="size-3.5 shrink-0 text-muted" aria-label="HTTP" />}
          {href ? (
            <a href={href} target="_blank" rel="noreferrer" className="inline-flex min-w-0 items-center gap-1 text-accent hover:underline" title={`Open ${href}`}>
              <span className="truncate">{first}</span>
              <ExternalLink className="size-3 shrink-0 opacity-70" aria-hidden />
            </a>
          ) : (
            <span className="truncate">{first ?? site.name}</span>
          )}
          {spec.domains.length > 1 && (
            <span className="shrink-0 text-xs text-faint" title={spec.domains.slice(1).join(", ")}>
              +{spec.domains.length - 1}
            </span>
          )}
        </div>
        <IngressLink site={site} className="text-xs text-muted hover:text-accent">
          Endpoint {site.name}
        </IngressLink>
      </div>
      <ul className="min-w-0 space-y-1.5">
        {routes.map((r, i) => (
          <li key={i} className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1 text-xs">
            <PathChip r={r} />
            <ArrowRight className="size-3 shrink-0 text-faint" aria-hidden />
            {r.port > 0 && (
              <span className="font-mono tabular-nums" title="Port the edge forwards to on each node">
                :{r.port}
              </span>
            )}
            {r.standby ? (
              <Pill tone="warn" title="Gets traffic only while every active target is down">
                standby target
              </Pill>
            ) : (
              <span className="text-muted">
                {fan}
                {several && ` · ${balanceLabel(r.balance)}`}
              </span>
            )}
          </li>
        ))}
      </ul>
      <div className="flex shrink-0 flex-wrap items-center gap-1 md:justify-end">
        {spec.maintenance && <MaintenanceBadge />}
        <Pill tone={secure ? "ok" : ""}>{spec.tls === "off" ? "HTTP" : spec.tls === "acme" ? "Let's Encrypt" : "TLS"}</Pill>
        <Pill tone={edges ? "" : "warn"} title={edges ? "Nodes that answer for this domain" : "No node answers for this domain yet"}>
          {edges ? count(edges, "edge") : "no edges"}
        </Pill>
      </div>
    </li>
  );
}

/**
 * **Public routes**: the endpoints that send traffic to this service, with
 * the paths each one forwards, the port, TLS and the edges that answer.
 */
export function ServiceRoutes({ app, onExpose, note, onOpenIngress }: { app: Service; /** Absent: not possible now; `note` says why. */ onExpose?: () => void; note?: string; onOpenIngress: () => void }) {
  const q = useSites();
  const sites = sitesForApp(q.data, app.id);
  const { replicas, standbys } = fanOut(app.instances);
  const fan = `${count(replicas, "replica")}${standbys ? ` + ${standbys} standby` : ""}`;
  return (
    <Card
      flush
      title="Public routes"
      sub="Domains whose traffic reaches this service through the ingress."
      aside={
        <>
          <button type="button" className="btn sm" onClick={onOpenIngress}>
            <Waypoints className="i" />
            Open Ingress
          </button>
          <button type="button" className="btn sm pri" disabled={!onExpose} title={onExpose ? undefined : note} onClick={onExpose}>
            <Globe className="i" />
            Expose
          </button>
        </>
      }
    >
      {q.isLoading ? (
        <div className="p-4">
          <Skeleton rows={2} />
        </div>
      ) : q.isError ? (
        <ErrorNote error={q.error} />
      ) : sites.length === 0 ? (
        <p className="px-4 py-5 text-sm-dense text-muted">No domain routes to this service yet. Expose it to give it one.</p>
      ) : (
        <ul className="divide-y divide-line">
          {sites.map((s) => (
            <RouteRow key={s.id} site={s} routes={appRoutes(s, app.id)} fan={fan} several={replicas > 1} />
          ))}
        </ul>
      )}
      {note && <p className="border-t border-line px-4 py-2 text-xs text-muted">{note}.</p>}
    </Card>
  );
}
