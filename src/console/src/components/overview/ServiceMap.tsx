// The services of every project on one line each: a bar and a count per
// environment. The names show when a project is opened, or for the state that
// is picked above the list. Projects with problems come first.
import { Link } from "@tanstack/react-router";
import { Box, ChevronRight, Plus } from "lucide-react";
import { useState } from "react";

import type { Workloads } from "../../api/explorer";
import { projectColor } from "../../api/workloads";
import { STATE_LABEL, STATE_ORDER, type ServiceState, type StatedService, countStates, envServices, isRunning, projectRank, serviceWhy } from "../../lib/overview";
import type { TreeEnv, TreeProject } from "../../lib/explorerTree";
import { ErrorNote, Skeleton } from "../ui";
import { Card, FEmpty } from "../ui/forge";

const CHIPS = 12;
const PROJECTS = 8;

const envParams = (p: TreeProject, e: TreeEnv) => ({ projectId: p.id || "unassigned", envId: e.id });

/** One environment on a project's line: its name, a bar by state and how many run. */
function EnvPill({ p, env }: { p: TreeProject; env: TreeEnv }) {
  const list = envServices(env);
  const parts = STATE_ORDER.map((state) => ({ state, n: list.filter((x) => x.state === state).length })).filter((x) => x.n > 0);
  const up = list.filter((x) => isRunning(x.state)).length;
  const worst = parts[0]?.state;
  const problems = list.filter((x) => x.state === "down" || x.state === "degraded");
  const title = [`${env.name}: ${up} of ${list.length} running`, ...problems.slice(0, 5).map((x) => `${x.s.name}: ${serviceWhy(x.s) || STATE_LABEL[x.state].toLowerCase()}`), problems.length > 5 && `and ${problems.length - 5} more`].filter(Boolean).join("\n");
  return (
    <Link to="/projects/$projectId/env/$envId" params={envParams(p, env)} title={title} className={`ov-pill ${worst === "down" || worst === "degraded" ? `hot s-${worst}` : ""}`}>
      <span className="trunc">{env.name}</span>
      {list.length > 0 && (
        <span className="b" aria-hidden>
          {parts.map((x) => (
            <i key={x.state} className={`s-${x.state}`} style={{ flexGrow: x.n }} />
          ))}
        </span>
      )}
      <b>{list.length ? `${up}/${list.length}` : "–"}</b>
    </Link>
  );
}

/** The services of one environment by name. */
function EnvServices({ p, env, list, cluster }: { p: TreeProject; env: TreeEnv; list: StatedService[]; cluster?: string }) {
  const [all, setAll] = useState(false);
  return (
    <div className="ov-env">
      <Link to="/projects/$projectId/env/$envId" params={envParams(p, env)} className="who trunc" title={cluster ? `${env.name}, cluster ${cluster}` : env.name}>
        {env.name}
      </Link>
      <div className="chips">
        {!list.length && <span className="xs faint">No services yet</span>}
        {(all ? list : list.slice(0, CHIPS)).map(({ s, state }) => {
          const why = serviceWhy(s);
          return (
            <Link key={s.id} className={`ov-chip s-${state}`} to="/services/$serviceId" params={{ serviceId: s.id }} title={`${s.name}: ${STATE_LABEL[state].toLowerCase()}${why ? `, ${why}` : ""}`}>
              <i aria-hidden />
              <span className="trunc">{s.name}</span>
              <span className="sr-only">{STATE_LABEL[state]}</span>
            </Link>
          );
        })}
        {list.length > CHIPS && (
          <button type="button" className="ov-chip more" onClick={() => setAll(!all)}>
            {all ? "Fewer" : `+${list.length - CHIPS}`}
          </button>
        )}
      </div>
    </div>
  );
}

function ProjectLine({ p, w, only }: { p: TreeProject; w: Workloads; only: ServiceState | null }) {
  const [open, setOpen] = useState(false);
  const color = projectColor(w.projects.find((x) => x.id === p.id));
  const envs = p.envs.map((env) => ({ env, list: envServices(env).filter((x) => !only || x.state === only) })).filter((x) => !only || x.list.length > 0);
  const name = <span className="trunc" title={p.name}>{p.name}</span>;
  return (
    <section className="ov-proj">
      <div className="ln">
        <button type="button" className="tog" aria-expanded={open || !!only} aria-label={`Services of ${p.name}`} disabled={!!only || !p.envs.length} onClick={() => setOpen(!open)}>
          <ChevronRight aria-hidden />
        </button>
        <div className="who">
          <span className="tile" style={{ ["--c" as string]: color }} aria-hidden>
            {(p.name.trim()[0] ?? "?").toUpperCase()}
          </span>
          {p.id ? <Link to="/projects/$projectId" params={{ projectId: p.id }} className="nm trunc">{name}</Link> : <b className="trunc">{name}</b>}
        </div>
        <div className="pills">{p.envs.length ? p.envs.map((e) => <EnvPill key={e.id} p={p} env={e} />) : <span className="xs faint">No environments yet</span>}</div>
      </div>
      {(open || only) && envs.map(({ env, list }) => <EnvServices key={env.id} p={p} env={env} list={list} cluster={w.clusterOf(env.clusterId)?.name} />)}
    </section>
  );
}

export function ServiceMap({ w }: { w: Workloads }) {
  const [only, setOnly] = useState<ServiceState | null>(null);
  const [all, setAll] = useState(false);
  const counts = countStates(w.tree);
  const states = STATE_ORDER.filter((s) => counts[s] > 0);
  // A state that no service has any more filters nothing.
  const filter = only && counts[only] > 0 ? only : null;
  const projects = w.tree
    .filter((p) => !filter || p.envs.some((e) => envServices(e).some((x) => x.state === filter)))
    .sort((a, b) => projectRank(a) - projectRank(b));
  const more = projects.length - PROJECTS;
  return (
    <Card flush title="Services" icon={<Box className="i" />} aside={<><Link className="btn sm" to="/projects">All projects</Link><Link className="btn sm" to="/services">All services</Link></>}>
      {w.error ? (
        <div className="p-4"><ErrorNote error={w.error} /></div>
      ) : w.isLoading ? (
        <div className="p-4"><Skeleton rows={4} /></div>
      ) : !w.tree.length ? (
        <FEmpty icon={<Box className="i" />} title="Create your first project" action={<Link className="btn pri sm" to="/projects/new"><Plus className="i" />New project</Link>}>
          A project holds environments (production, staging) and their services.
        </FEmpty>
      ) : (
        <>
          {states.length > 0 && (
            <div className="ov-legend" role="group" aria-label="Show services by state">
              {states.map((s) => (
                <button key={s} type="button" className={`s-${s} ${filter === s ? "on" : ""}`} aria-pressed={filter === s} onClick={() => setOnly(filter === s ? null : s)}>
                  <i aria-hidden />
                  <b>{counts[s]}</b> {STATE_LABEL[s]}
                </button>
              ))}
            </div>
          )}
          {(all ? projects : projects.slice(0, PROJECTS)).map((p) => (
            <ProjectLine key={p.key} p={p} w={w} only={filter} />
          ))}
          {more > 0 && (
            <button type="button" className="ov-more" onClick={() => setAll(!all)}>
              {all ? "Show fewer projects" : `Show ${more} more project${more === 1 ? "" : "s"}`}
            </button>
          )}
        </>
      )}
    </Card>
  );
}
