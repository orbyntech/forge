import {
  ArrowRightLeft,
  FileCode2,
  Gauge,
  Globe,
  Loader2,
  Lock,
  Rocket,
  Route,
  ScrollText,
  Server,
  ShieldCheck,
  Wrench,
} from "lucide-react";
import { Link } from "@tanstack/react-router";
import { type ReactNode, useState } from "react";

import { useServers } from "../../api/hooks";
import {
  type Site,
  type SiteSpec,
  useSiteRun,
  useSites,
  useUpdateSite,
} from "../../api/ingress";
import { errorText, useToast } from "../../app/toast";
import { FormPage, TILE, type TileTone } from "../FormPage";
import { Button, Confirm, ErrorNote, Skeleton, ago } from "../ui";
import { AccessSection } from "./EditorAccess";
import { AccessLogQuery, ConfigSection, LogsSection } from "./EditorConfig";
import { DomainsSection } from "./EditorDomains";
import { MaintenanceSection } from "./EditorMaintenance";
import { PerformanceSection } from "./EditorPerformance";
import { PlacementSection } from "./EditorPlacement";
import { RedirectsSection } from "./EditorRedirects";
import { RoutingSection } from "./EditorRouting";
import { SslSection } from "./EditorSsl";
import { type EndpointForm, formFromSite, formProblems, toBody } from "./endpointForm";
import { MaintenanceBadge } from "./EndpointParts";
import { shortId } from "../../lib/shortId";

type SectionId =
  | "domains"
  | "routing"
  | "performance"
  | "access"
  | "ssl"
  | "redirects"
  | "maintenance"
  | "config"
  | "logs"
  | "placement";
const SECTIONS: { id: SectionId; label: string; icon: typeof Globe }[] = [
  { id: "domains", label: "Domains", icon: Globe },
  { id: "routing", label: "Routing", icon: Route },
  { id: "performance", label: "Performance", icon: Gauge },
  { id: "access", label: "Access", icon: ShieldCheck },
  { id: "ssl", label: "SSL", icon: Lock },
  { id: "redirects", label: "Redirects", icon: ArrowRightLeft },
  { id: "maintenance", label: "Maintenance", icon: Wrench },
  { id: "config", label: "Config file", icon: FileCode2 },
  { id: "logs", label: "Logs", icon: ScrollText },
  { id: "placement", label: "Placement", icon: Server },
];

const SECTION_TONE: Record<SectionId, TileTone> = {
  domains: "sky",
  routing: "indigo",
  performance: "orange",
  access: "pink",
  ssl: "teal",
  redirects: "violet",
  maintenance: "warn",
  config: "accent",
  logs: "warn",
  placement: "ok",
};

function EndpointCrumb() {
  return <Link to="/ingress">Ingress</Link>;
}

/** The full endpoint editor for a saved endpoint, looked up by id so it follows the list. */
export function EndpointEditor({
  siteId,
  onClose,
}: {
  siteId: string;
  onClose: () => void;
}) {
  const sites = useSites();
  const site = sites.data?.find((s) => s.id === siteId);
  if (!site) {
    return (
      <FormPage back={<EndpointCrumb />} current="Endpoint" title="Endpoint">
        {sites.error ? (
          <ErrorNote error={sites.error} />
        ) : sites.isLoading ? (
          <Skeleton rows={3} />
        ) : (
          <p className="text-xs text-muted">This endpoint no longer exists.</p>
        )}
      </FormPage>
    );
  }
  return <Editor key={site.id} site={site} onClose={onClose} />;
}

const snapshot = (f: EndpointForm) => JSON.stringify(toBody(f));

function Editor({ site, onClose }: { site: Site; onClose: () => void }) {
  const toast = useToast();
  const [state, setState] = useState(() => {
    const f = formFromSite(site);
    return { f, baseline: snapshot(f) };
  });
  const [section, setSection] = useState<SectionId>("domains");
  const [discard, setDiscard] = useState(false);
  const f = state.f;
  const set = (p: Partial<EndpointForm>) =>
    setState((s) => ({ ...s, f: { ...s.f, ...p } }));
  const setSpec = (p: Partial<SiteSpec>) =>
    setState((s) => ({ ...s, f: { ...s.f, spec: { ...s.f.spec, ...p } } }));
  const dirty = snapshot(f) !== state.baseline;
  const problems = formProblems(f);
  const update = useUpdateSite();
  const run = useSiteRun();
  const nodes = useServers().data ?? [];
  const host = (id: string) =>
    nodes.find((n) => n.id === id)?.hostname ?? shortId(id);

  const save = () =>
    update.mutate(
      { id: site.id, body: toBody(f) },
      {
        onSuccess: () => {
          // Passwords are stored now: the users keep them unless changed again.
          setState((s) => {
            const next = {
              ...s.f,
              users: s.f.users.map((u) => ({
                ...u,
                saved: true,
                password: "",
              })),
            };
            return { f: next, baseline: snapshot(next) };
          });
          toast("Saved. Press Apply to push it to the edges.");
        },
        onError: (e) => toast(errorText(e), "error"),
      },
    );
  const apply = () =>
    run.mutate(
      { id: site.id, action: "apply" },
      {
        onSuccess: (r) => {
          const failed = (r.edges ?? []).filter(
            (e) => e.result?.status !== "succeeded",
          );
          if (failed.length)
            toast(
              `Apply failed on ${failed.map((x) => host(x.server_id)).join(", ")}: ${failed[0]?.result?.error ?? ""}`,
              "error",
            );
          else
            toast(
              `Applied on ${r.edges?.length ?? 0} edge${r.edges?.length === 1 ? "" : "s"}`,
            );
        },
        onError: (e) => toast(errorText(e), "error"),
      },
    );

  const body: Record<SectionId, ReactNode> = {
    domains: <DomainsSection f={f} setSpec={setSpec} />,
    routing: <RoutingSection f={f} set={set} />,
    performance: (
      <PerformanceSection f={f} setSpec={setSpec} site={site} dirty={dirty} />
    ),
    access: <AccessSection f={f} set={set} setSpec={setSpec} />,
    ssl: <SslSection f={f} setSpec={setSpec} site={site} dirty={dirty} />,
    redirects: <RedirectsSection f={f} set={set} />,
    maintenance: <MaintenanceSection f={f} setSpec={setSpec} saved={site.config.spec.maintenance ?? false} />,
    config: <ConfigSection f={f} setSpec={setSpec} />,
    logs: (
      <>
        <AccessLogQuery f={f} setSpec={setSpec} />
        <LogsSection site={site} />
      </>
    ),
    placement: <PlacementSection f={f} set={set} site={site} />,
  };

  const footer = (
    <>
        <span className="min-w-0 flex-1 truncate text-xs" title={problems[0]}>
          {problems.length ? (
            <span className="text-warn">{problems[0]}</span>
          ) : dirty ? (
            <span className="text-muted">Unsaved changes</span>
          ) : (
            <span className="text-faint">
              Saved {ago(site.updated_at)}. Saving never applies.
            </span>
          )}
        </span>
        <Button
          type="button"
          variant="ghost"
          onClick={() => (dirty ? setDiscard(true) : onClose())}
        >
          Close
        </Button>
        <Button
          type="button"
          disabled={run.isPending || dirty}
          title={
            dirty
              ? "Save first: Apply pushes the saved endpoint"
              : "Push the saved config to every edge (tested with nginx -t first)"
          }
          onClick={apply}
        >
          {run.isPending ? (
            <Loader2 className="size-4 animate-spin" />
          ) : (
            <Rocket className="size-4" />
          )}{" "}
          Apply
        </Button>
        <Button
          type="button"
          variant="primary"
          disabled={update.isPending || !dirty || problems.length > 0}
          title={problems[0]}
          onClick={save}
        >
          {update.isPending && <Loader2 className="size-4 animate-spin" />} Save
        </Button>
      </>
  );

  return (
    <FormPage
      back={<EndpointCrumb />}
      current={site.name}
      title={
        <span className="inline-flex max-w-full flex-wrap items-center gap-2">
          <span className="min-w-0 break-words">Endpoint · {site.name}</span>
          {site.config.spec.maintenance && <MaintenanceBadge />}
        </span>
      }
      description={f.spec.domains[0] ?? undefined}
      footer={footer}
    >
      <div className="grid min-w-0 gap-4 min-[721px]:grid-cols-[11rem_minmax(0,1fr)]">
        <nav
          aria-label="Endpoint sections"
          className="min-w-0 min-[721px]:sticky min-[721px]:top-0 min-[721px]:self-start"
        >
          <ol className="flex gap-1 overflow-x-auto min-[721px]:flex-col">
            {SECTIONS.map(({ id, label, icon: Icon }) => (
              <li key={id} className="shrink-0">
                <button
                  type="button"
                  aria-current={section === id ? "page" : undefined}
                  onClick={() => setSection(id)}
                  className={`flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left text-xs focus-visible:outline-2 focus-visible:outline-accent ${section === id ? "bg-accent-soft text-accent" : "text-muted hover:bg-panel-2 hover:text-fg"}`}
                >
                  <span className={`grid size-5 shrink-0 place-items-center rounded ${TILE[SECTION_TONE[id]]}`}>
                    <Icon className="size-3" />
                  </span>
                  <span className="min-w-0 flex-1 truncate">{label}</span>
                </button>
              </li>
            ))}
          </ol>
        </nav>
        <div className="min-w-0 rounded-lg border border-line bg-panel px-4 py-4">{body[section]}</div>
      </div>
      {discard && (
        <Confirm
          open
          onOpenChange={(o) => !o && setDiscard(false)}
          title="Discard unsaved changes?"
          body="Your edits to this endpoint are lost. Nothing on the edges changes."
          confirmLabel="Discard"
          onConfirm={onClose}
        />
      )}
    </FormPage>
  );
}
