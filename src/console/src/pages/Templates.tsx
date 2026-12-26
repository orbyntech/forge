// Templates (design/plans/mockups/templates.html): compose stack templates as
// feature cards, then the package catalogue. Full-project stacks (forge.yml)
// are not built yet (ui-replacement.md); "Use this stack" opens New stack.
// Package details stay at /app-store/$packageId.
import { Link } from "@tanstack/react-router";
import { ArrowRight, CircleArrowUp, Download, Layers, PackageCheck, Rocket, Search, Sparkles, Tag } from "lucide-react";
import { useMemo, useState, type CSSProperties } from "react";

import { useMyCapabilities } from "../api/access";
import { useCatalog, useInstallations } from "../api/hooks";
import { useUpdateRows } from "../api/packageUpdates";
import { useStackTemplates } from "../api/stacks";
import type { CatalogPackage, PackageCategory } from "../api/types";
import { useCrumbs } from "../app/crumbs";
import { errorText } from "../app/toast";
import { InstallWizard } from "../components/InstallWizard";
import { PackageUpdateBadge } from "../components/updates/PackageUpdateBadge";
import { CATEGORIES, categoryIcon } from "../components/packageCategories";
import { Select, Skeleton } from "../components/ui";
import { FEmpty, Hint, PageHead, Pill } from "../components/ui/forge";

const KINDS: { id: CatalogPackage["kind"]; label: string; tone: "acc" | "teal" | "vio" }[] = [
  { id: "container", label: "Container", tone: "acc" },
  { id: "native", label: "Native install", tone: "teal" },
  { id: "plugin", label: "Plugin", tone: "vio" },
];
const TILE: Record<string, string> = { databases: "var(--color-ok)", monitoring: "var(--color-orange)", storage: "var(--color-teal)", web: "var(--color-accent)", devops: "var(--color-violet)", runtimes: "var(--color-indigo)" };
const FEAT = ["", "alt", "alt2"];

/** Top-level service names of a compose file (`services:` children), for the stack chips. */
function composeServices(compose: string): string[] {
  const out: string[] = [];
  let inServices = false;
  for (const line of compose.split("\n")) {
    if (/^services:\s*$/.test(line)) inServices = true;
    else if (/^\S/.test(line)) inServices = false;
    else if (inServices) {
      const m = /^ {2}([A-Za-z0-9_.-]+):\s*$/.exec(line);
      if (m?.[1]) out.push(m[1]);
    }
  }
  return out;
}

/** `/templates`: ready-made stacks and the package catalogue. */
export function Templates() {
  const catalog = useCatalog();
  const stacks = useStackTemplates();
  const installations = useInstallations().data ?? [];
  const updates = useUpdateRows();
  const [filter, setFilter] = useState<{ q: string; cat: PackageCategory | "all"; kind: string }>({ q: "", cat: "all", kind: "" });
  const [chosen, setChosen] = useState<CatalogPackage | null>(null);
  const caps = useMyCapabilities().data;
  useCrumbs([{ label: "Templates" }]);
  const packages = useMemo(() => (Array.isArray(catalog.data?.packages) ? catalog.data.packages : []), [catalog.data]);
  const needle = filter.q.trim().toLowerCase();
  const shown = packages.filter((p) => (filter.cat === "all" || p.category === filter.cat) && (!filter.kind || p.kind === filter.kind) && `${p.name} ${p.summary} ${p.id}`.toLowerCase().includes(needle));
  const nodesWith = (id: string) => new Set(installations.filter((i) => i.package === id && i.status === "installed").map((i) => i.server_id)).size;
  const cats = CATEGORIES.filter((c) => packages.some((p) => p.category === c.id));
  const stackList = Array.isArray(stacks.data) ? stacks.data : [];

  return (
    <>
      <PageHead
        title="Templates"
        sub="Ready-made stacks and packages with good defaults. What you deploy becomes a normal service or installation you can edit."
        actions={
          <>
            {caps?.nodes_view && (
              <Link to="/apps-installed" className="btn" title="Packages installed on your nodes">
                <PackageCheck className="i" />
                Installed
              </Link>
            )}
            {caps?.software_updates && (
              <Link to="/apps-updates" className="btn" title="Newer versions of the packages installed on your nodes">
                <CircleArrowUp className="i" />
                Updates
              </Link>
            )}
            <Link to="/stacks/new" className="btn">
              <Layers className="i" />
              New stack
            </Link>
          </>
        }
      />
      <div className="secth">
        <h2>Compose stacks</h2>
        <span className="sm muted">Several services in one compose file, deployed as a stack</span>
      </div>
      {stacks.isLoading ? (
        <Skeleton rows={2} />
      ) : stacks.isError ? (
        <Hint tone="bad">Stack templates could not be loaded: {errorText(stacks.error)}</Hint>
      ) : stackList.length === 0 ? (
        <Hint>This server offers no stack templates.</Hint>
      ) : (
        <div className="feat">
          {stackList.map((t, i) => {
            const svcs = composeServices(t.compose);
            return (
              <div key={t.id} className={`feat-card ${FEAT[i % FEAT.length]}`}>
                <div className="row">
                  <Layers className="i" style={{ width: 22, height: 22 }} aria-hidden />
                  <div style={{ minWidth: 0 }}>
                    <b style={{ fontSize: 15 }}>{t.title}</b>
                    <div className="xs" style={{ opacity: 0.8 }}>
                      {t.category || "stack"} · {svcs.length} service{svcs.length === 1 ? "" : "s"}
                    </div>
                  </div>
                </div>
                <p>{t.description}</p>
                {svcs.length > 0 && (
                  <div className="chips2">
                    {svcs.map((s) => (
                      <span key={s}>{s}</span>
                    ))}
                  </div>
                )}
                <Link to="/stacks/new" className="btn sm">
                  Use this stack
                  <ArrowRight className="i" />
                </Link>
              </div>
            );
          })}
        </div>
      )}
      <div className="secth">
        <h2>Catalogue</h2>
        <span className="sm muted">{catalog.isLoading ? "" : `${shown.length} of ${packages.length}`}</span>
      </div>
      <div className="card dt mb">
        <div className="fbar" style={{ borderRadius: "var(--f-r)" }}>
          <label className="fsearch">
            <Search className="i" />
            <input placeholder="Search templates" aria-label="Search templates" value={filter.q} onChange={(e) => setFilter((f) => ({ ...f, q: e.target.value }))} data-bare />
          </label>
          <div className="qwrap">
            <div className="qseg" role="group" aria-label="Category">
              <button type="button" className={filter.cat === "all" ? "on" : ""} aria-pressed={filter.cat === "all"} onClick={() => setFilter((f) => ({ ...f, cat: "all" }))}>
                All<span className="c">{packages.length}</span>
              </button>
              {cats.map((c) => (
                <button key={c.id} type="button" className={filter.cat === c.id ? "on" : ""} aria-pressed={filter.cat === c.id} onClick={() => setFilter((f) => ({ ...f, cat: c.id }))}>
                  <c.icon className="i" />
                  {c.label}
                  <span className="c">{packages.filter((p) => p.category === c.id).length}</span>
                </button>
              ))}
            </div>
          </div>
          <div className="ftools">
            <div style={{ minWidth: 160 }}>
              <Select aria-label="Type" value={filter.kind} onChange={(e) => setFilter((f) => ({ ...f, kind: e.target.value }))}>
                <option value="">Any type</option>
                {KINDS.map((k) => (
                  <option key={k.id} value={k.id}>
                    {k.label}
                  </option>
                ))}
              </Select>
            </div>
          </div>
        </div>
      </div>
      {catalog.isLoading ? (
        <Skeleton rows={6} />
      ) : catalog.isError ? (
        <Hint tone="bad">The catalogue could not be loaded: {errorText(catalog.error)}</Hint>
      ) : (
        <div className="grid gauto">
          {shown.map((p) => {
            const Icon = categoryIcon(p.category);
            const n = nodesWith(p.id);
            const kind = KINDS.find((k) => k.id === p.kind);
            return (
              <article
                key={p.id}
                className="card click tpl"
                tabIndex={0}
                aria-label={`${p.name}: deploy`}
                onClick={(e) => !(e.target as HTMLElement).closest("a, button") && setChosen(p)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" && e.target === e.currentTarget) setChosen(p);
                }}
              >
                <div className="row" style={{ gap: 12 }}>
                  <span className="tile" style={{ "--c": TILE[p.category] ?? "var(--color-accent)" } as CSSProperties}>
                    <Icon className="i" />
                  </span>
                  <div className="grow" style={{ minWidth: 0 }}>
                    <h4 className="trunc">
                      <Link to="/app-store/$packageId" params={{ packageId: p.id }}>
                        {p.name}
                      </Link>
                    </h4>
                    <div className="stats">
                      <span>{CATEGORIES.find((c) => c.id === p.category)?.label ?? p.category}</span>
                      <span title={p.versions.join(", ")}>
                        <Tag />v{p.versions[0] ?? "—"}
                      </span>
                      <span title="Nodes it is installed on">
                        <Download />
                        {n || "—"}
                      </span>
                    </div>
                  </div>
                  {n > 0 && <Pill tone="ok">on {n} node{n === 1 ? "" : "s"}</Pill>}
                </div>
                {updates.some((r) => r.package === p.id && r.kind && !r.quiet) && (
                  <div className="flex min-w-0">
                    <PackageUpdateBadge rows={updates.filter((r) => r.package === p.id)} />
                  </div>
                )}
                <p>{p.summary}</p>
                <div className="foot">
                  {kind && <Pill tone={kind.tone}>{kind.label}</Pill>}
                  {p.os.includes("windows") && <Pill tone="ind">Windows too</Pill>}
                  <button type="button" className="btn sm pri go" onClick={() => setChosen(p)}>
                    <Rocket className="i" />
                    Deploy
                  </button>
                </div>
              </article>
            );
          })}
          {shown.length === 0 && (
            <div className="card" style={{ gridColumn: "1 / -1" }}>
              <FEmpty icon={<Search className="i" />} title={packages.length ? "No templates match" : "The catalogue is empty"}>
                {packages.length ? "Try another category or type." : "This server ships no packages."}
              </FEmpty>
            </div>
          )}
        </div>
      )}
      {(catalog.data?.roadmap?.length ?? 0) > 0 && filter.cat === "all" && !needle && (
        <>
          <div className="secth">
            <h2 className="row">
              <Sparkles className="i" />
              Coming soon
            </h2>
          </div>
          <div className="grid g4">
            {(catalog.data?.roadmap ?? []).map((r) => (
              <div key={r.name} className="card bd" style={{ borderStyle: "dashed" }}>
                <b className="sm">{r.name}</b>
                <p className="xs muted" style={{ margin: "2px 0 0" }}>
                  {r.description}
                </p>
              </div>
            ))}
          </div>
        </>
      )}
      <InstallWizard pkg={chosen} catalog={packages} open={!!chosen} onOpenChange={(o) => !o && setChosen(null)} />
    </>
  );
}
