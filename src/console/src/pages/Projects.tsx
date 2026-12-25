// Projects (design/plans/mockups/projects.html): every project with its
// environments, as cards or as the nested service table.
import { Link, Navigate, useNavigate, useSearch } from "@tanstack/react-router";
import { FolderPlus, LayoutGrid, Layers, Lock, Plus, Rows3, Search } from "lucide-react";

import { useWorkloads, type Workloads } from "../api/explorer";
import { useCrumbs } from "../app/crumbs";
import { usePref } from "../app/prefs";
import { FEmpty, PageHead, StatusBadge } from "../components/ui/forge";
import { ProjectTile, ServicesTable } from "../components/workloads/bits";
import { svcStatus } from "../components/workloads/status";
import { ErrorNote, Skeleton } from "../components/ui";

type View = "grid" | "list";
const decodeView = (raw: string | null): View => (raw === "list" ? "list" : "grid");

/** `/projects`: project cards (or the nested service table); old `?sel=` links redirect to the matching page. */
export function Projects() {
  const search = useSearch({ from: "/projects" });
  const navigate = useNavigate({ from: "/projects" });
  const w = useWorkloads();
  const [view, setView] = usePref<View>("forge.projects.view", decodeView);
  useCrumbs([{ label: "Projects" }]);

  const redirect = legacyTarget(search.sel, w);
  if (redirect) return redirect;

  const q = (search.q ?? "").trim().toLowerCase();
  const projects = w.tree.filter((p) => `${p.name} ${p.description}`.toLowerCase().includes(q));
  const setQ = (v: string) => void navigate({ search: (s) => ({ ...s, q: v || undefined }), replace: true });

  return (
    <>
      <PageHead
        title="Projects"
        sub="An application and all its environments."
        info={<p>A <b>project</b> is your application. It has <b>environments</b> (production, staging), and each environment targets one cluster. An environment holds <b>services</b>: containers, compose stacks or Linux daemons.</p>}
        actions={
          <Link to="/projects/new" className="btn pri">
            <Plus className="i" />
            New project
          </Link>
        }
      />
      <div className="row wrap mb">
        <label className="fsearch" style={{ flex: "1 1 240px", maxWidth: 360 }}>
          <Search className="i" />
          <input placeholder="Search projects" aria-label="Search projects" value={search.q ?? ""} onChange={(e) => setQ(e.target.value)} data-bare />
        </label>
        <span className="grow" />
        <div className="seg" role="group" aria-label="View">
          <button type="button" className={view === "grid" ? "on" : ""} aria-pressed={view === "grid"} onClick={() => setView("grid")}>
            <LayoutGrid className="i" />
            Cards
          </button>
          <button type="button" className={view === "list" ? "on" : ""} aria-pressed={view === "list"} onClick={() => setView("list")}>
            <Rows3 className="i" />
            Nested table
          </button>
        </div>
      </div>
      {w.error ? (
        <ErrorNote error={w.error} />
      ) : w.isLoading ? (
        <Skeleton rows={6} />
      ) : view === "list" ? (
        <ServicesTable rows={w.rows.filter((r) => projects.includes(r.project))} storageKey="projects-services" empty={<FEmpty icon={<Layers className="i" />} title="No services yet" action={<Link to="/services/new" className="btn sm pri">New service</Link>} />} />
      ) : (
        <div className="grid gauto">
          {projects.map((p) => {
            const services = p.envs.flatMap((e) => e.services);
            const containers = services.filter((s) => s.runtime !== "systemd").length;
            const card = (
              <>
                <div className="bd">
                  <div className="row">
                    <ProjectTile project={{ name: p.name, color: w.projects.find((x) => x.id === p.id)?.color }} />
                    <div className="grow" style={{ minWidth: 0 }}>
                      <b className="trunc" style={{ display: "block" }} title={p.name}>
                        {p.name}
                      </b>
                      <div className="xs faint trunc">{w.projects.find((x) => x.id === p.id)?.owner ?? (p.id ? "No owner set" : "Environments without a project")}</div>
                    </div>
                  </div>
                  {p.description && <p className="sm muted">{p.description}</p>}
                  <div className="col mt" style={{ gap: 6 }}>
                    {p.envs.map((e) => {
                      const bad = e.services.filter((s) => ["failed", "degraded"].includes(svcStatus(s))).length;
                      return (
                        <div key={e.id} className="row sm">
                          <span className="grow trunc row" style={{ gap: 4 }}>
                            <Layers className="i faint" />
                            {p.id ? e.name : <Link to="/projects/$projectId/env/$envId" params={{ projectId: "unassigned", envId: e.id }}>{e.name}</Link>}
                            {e.protected && <Lock className="i faint" aria-label="protected" />}
                          </span>
                          <span className="faint">{e.services.length} svc</span>
                          {bad ? <StatusBadge status="failed" label={`${bad} issue${bad === 1 ? "" : "s"}`} /> : e.services.length ? <StatusBadge status="healthy" label="ok" /> : <StatusBadge status="" label="empty" />}
                        </div>
                      );
                    })}
                    {!p.envs.length && <span className="muted sm">No environments yet</span>}
                  </div>
                </div>
                <div className="pager">
                  <span className="sm muted">
                    {services.length} service{services.length === 1 ? "" : "s"}
                  </span>
                  <span className="grow" />
                  <span className="sm faint">
                    {containers} containers · {services.length - containers} native
                  </span>
                </div>
              </>
            );
            return p.id ? (
              <Link key={p.key} to="/projects/$projectId" params={{ projectId: p.id }} className="card click" style={{ color: "inherit", textDecoration: "none" }}>
                {card}
              </Link>
            ) : (
              <div key={p.key} className="card" title="Environments created before projects were required. Attach them to a project on their environment page.">
                {card}
              </div>
            );
          })}
          <Link to="/projects/new" className="card click empty" style={{ borderStyle: "dashed", display: "grid", placeItems: "center", minHeight: 160 }}>
            <FolderPlus className="i" />
            <div>New project</div>
          </Link>
          {!w.tree.length && (
            <div className="sm muted" style={{ alignSelf: "center" }}>
              No projects yet. Create one, or start from a <Link to="/templates">template</Link>.
            </div>
          )}
          {q && !projects.length && w.tree.length > 0 && <div className="sm muted">No project matches “{search.q}”.</div>}
        </div>
      )}
    </>
  );
}

/** Where a pre-redesign `?sel=` link points, once the data to resolve it has loaded. */
function legacyTarget(sel: string | undefined, w: Workloads) {
  if (!sel) return null;
  const [kind, id = ""] = sel.split(":");
  if (kind === "project" && id) return <Navigate to="/projects/$projectId" params={{ projectId: id }} replace />;
  if (kind === "service" && id) return <Navigate to="/services/$serviceId" params={{ serviceId: id }} replace />;
  if (kind === "env" && id) {
    const env = w.environments.find((e) => e.id === id);
    if (env) return <Navigate to="/projects/$projectId/env/$envId" params={{ projectId: env.project_id ?? "unassigned", envId: id }} replace />;
    if (w.isLoading) return <Skeleton rows={4} />;
  }
  return null;
}
