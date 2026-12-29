// New service (design/plans/mockups/new-service.html): a four-step wizard.
// Type → Where → Configure → Review. Git builds, Windows services, node
// groups and autoscale are not built yet (ui-replacement.md); a compose stack
// and a database open their own flows (new stack, templates).
import { Link, useNavigate, useSearch } from "@tanstack/react-router";
import { ArrowLeft, ArrowRight, Boxes, Database, Layers, LayoutGrid, Loader2, Plus, Rocket, ServerCog } from "lucide-react";
import { useState, type CSSProperties, type ReactNode } from "react";

import { ApiError } from "../api/client";
import { useAllEnvironments, useClusters, useDeployService, usePlaceService, useProjects, useSaveService, useServers } from "../api/hooks";
import type { EditableRuntime, ServiceInput } from "../api/types";
import { useCrumbs } from "../app/crumbs";
import { errorText, useToast } from "../app/toast";
import { NewEnvironmentDrawer } from "../components/EnvironmentDialogs";
import { ProjectDrawer } from "../components/ProjectDialogs";
import { CreateBasics, type CreateBasicsValue } from "../components/service-editor/BasicsSection";
import { ServiceEditor } from "../components/service-editor/ServiceEditor";
import { allIssues, cleanInput, emptyInput, forSwarm, serviceFacts, switchKind } from "../components/service-editor/sections";
import { toComposeYaml } from "../components/service-editor/yaml";
import { CopyButton, ErrorNote, Skeleton } from "../components/ui";
import { Card, FEmpty, Hint, PageHead } from "../components/ui/forge";
import { ModeBadge, Toggle, schedulerOf } from "../components/workloads/bits";
import { shortId } from "../lib/shortId";

const STEPS = ["Type", "Where", "Configure", "Review"] as const;

interface KindCard {
  id: EditableRuntime | "stack" | "database";
  title: string;
  text: string;
  icon: ReactNode;
  color: string;
}

const KIND_CARDS: KindCard[] = [
  { id: "container", title: "Container image", text: "Any image from a registry, run with the docker CLI on the nodes you pick.", icon: <Boxes className="i" />, color: "var(--color-accent)" },
  { id: "stack", title: "Compose stack", text: "A docker-compose file with several services.", icon: <Layers className="i" />, color: "var(--color-violet)" },
  { id: "database", title: "Database", text: "PostgreSQL, Redis, MariaDB… from the templates.", icon: <Database className="i" />, color: "var(--color-ok)" },
  { id: "systemd", title: "Linux daemon", text: "A systemd service with its own user, restarted when it exits.", icon: <ServerCog className="i" />, color: "var(--color-teal)" },
];

const GUIDE: Record<EditableRuntime, string[]> = {
  container: ["Pulled on each chosen node and run with the docker CLI.", "On a Swarm cluster, Docker schedules the replicas.", "Deploys roll node by node; health checks decide when a node is done."],
  systemd: ["Installed on the nodes you choose, as a systemd unit.", "Runs as its own system user without a login shell.", "Logs come from journald."],
};

interface Form {
  step: number;
  basics: CreateBasicsValue;
  input: ServiceInput;
  deploy: boolean;
}

/**
 * `/services/new?environment=&k=&cluster=`: `environment` preselects the
 * environment (and so its project), `k` the kind (the wizard then opens on
 * step 2), `cluster` limits the environments to one cluster.
 */
export function NewService() {
  const search = useSearch({ from: "/services/new" });
  const envQ = useAllEnvironments();
  const projectsQ = useProjects();
  const clusters = useClusters().data ?? [];
  const servers = useServers().data ?? [];
  const save = useSaveService();
  const place = usePlaceService();
  const deploy = useDeployService();
  const navigate = useNavigate();
  const toast = useToast();
  const [form, setForm] = useState<Form>(() => ({
    step: search.k ? 1 : 0,
    basics: { project: "", environment: search.environment ?? "", name: "", nodes: [] },
    input: emptyInput(search.k ?? "container"),
    deploy: true,
  }));
  const [dialog, setDialog] = useState<"project" | "env" | null>(null);
  const [busy, setBusy] = useState(false);
  /** The server's validation message of the last create. */
  const [invalid, setInvalid] = useState("");
  useCrumbs([{ label: "Services", to: "/services" }, { label: "New service" }]);

  const projects = projectsQ.data ?? [];
  const environments = (envQ.data ?? []).filter((n) => !search.cluster || n.cluster_id === search.cluster);
  // A preselected environment decides the project until the user picks one.
  const preset = environments.find((n) => n.id === form.basics.environment);
  const basics: CreateBasicsValue = { ...form.basics, project: form.basics.project || preset?.project_id || "" };
  const env = environments.find((n) => n.id === basics.environment && n.project_id === basics.project);
  const cluster = clusters.find((c) => c.id === env?.cluster_id);
  const project = projects.find((p) => p.id === basics.project);
  // A Swarm cluster runs containers only; derived so a changed environment never leaves stale settings.
  const swarm = cluster?.mode === "swarm";
  const input = forSwarm(form.input, swarm);
  const basicsState = { mode: "create" as const, environment: env?.id ?? "", name: basics.name };
  const issues = allIssues(input, basicsState);
  const facts = serviceFacts(env?.name ?? "", basics.name);
  const set = (p: Partial<Form>) => setForm((f) => ({ ...f, ...p }));

  // What blocks moving past each step.
  const blockers = [
    "",
    !env ? "Choose the project and environment." : !basics.name ? "Name the service." : swarm && input.runtime !== "container" ? "A Swarm cluster runs containers only." : "",
    issues[0] ?? "",
    issues[0] ?? (form.deploy && !swarm && !basics.nodes.length ? "Choose nodes on step 2, or turn off Deploy now." : ""),
  ];

  const submit = async () => {
    if (!env || blockers[3]) return;
    setBusy(true);
    setInvalid("");
    let created = false;
    try {
      const svc = await save.mutateAsync({ ...cleanInput(input), environment_id: env.id, name: basics.name });
      created = true;
      if (basics.nodes.length && !swarm) await place.mutateAsync({ id: svc.id, placements: basics.nodes.map((server_id) => ({ server_id, role: "active" })) });
      if (form.deploy) {
        const jobs = await deploy.mutateAsync(svc.id);
        toast(swarm ? `Created ${svc.name}; deploying to the swarm` : `Created ${svc.name}; deploying to ${jobs.length} node${jobs.length === 1 ? "" : "s"}`);
      } else toast(`Created ${svc.name}. Deploy it when you are ready.`);
      void navigate({ to: "/services/$serviceId", params: { serviceId: svc.id } });
    } catch (e) {
      if (!created && e instanceof ApiError && e.status === 400) {
        setInvalid(e.message);
        set({ step: 2 });
      } else toast(errorText(e), "error");
    } finally {
      setBusy(false);
    }
  };

  const loading = envQ.isLoading || projectsQ.isLoading;
  const error = envQ.error ?? projectsQ.error;
  const kind = KIND_CARDS.find((k) => k.id === input.runtime) ?? KIND_CARDS[0]!;
  const sub = ["What it runs", swarm ? "Environment" : "Environment & nodes", input.runtime === "container" ? "Image, ports, variables" : "Command, user, variables", "Plan & deploy"];
  const placed = swarm ? "Docker Swarm places the replicas" : basics.nodes.length ? `${basics.nodes.length} node${basics.nodes.length === 1 ? "" : "s"}` : "no nodes yet";

  const body = () => {
    switch (form.step) {
      case 0:
        return (
          <div className="typegrid">
            {KIND_CARDS.map((k) => {
              const on = k.id === input.runtime;
              const pick = () => {
                if (k.id === "stack") return void navigate({ to: "/stacks/new", search: { environment: env?.id } });
                if (k.id === "database") return void navigate({ to: "/templates" });
                setForm((f) => ({ ...f, input: f.input.runtime === k.id ? f.input : switchKind(f.input, k.id as EditableRuntime), step: 1 }));
              };
              return (
                <div
                  key={k.id}
                  className={`pick ${on ? "on" : ""}`}
                  role="button"
                  tabIndex={0}
                  aria-pressed={on}
                  onClick={pick}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      pick();
                    }
                  }}
                >
                  <span className="tile" style={{ "--c": k.color } as CSSProperties}>
                    {k.icon}
                  </span>
                  <div>
                    <b>{k.title}</b>
                    <p>{k.text}</p>
                    {(k.id === "stack" || k.id === "database") && <p className="xs faint">Opens {k.id === "stack" ? "New stack" : "Templates"}</p>}
                  </div>
                </div>
              );
            })}
          </div>
        );
      case 1:
        return (
          <>
            <CreateBasics
              value={basics}
              onChange={(b) => set({ basics: b })}
              projects={projects}
              environments={environments}
              clusters={clusters}
              servers={servers}
              onNewProject={() => setDialog("project")}
              onNewEnvironment={() => setDialog("env")}
              swarm={swarm}
            />
            {env && (
              <div className="mt">
                <Hint>
                  {env.name} runs on <b>{cluster?.name ?? "no cluster"}</b> {cluster && <ModeBadge cluster={cluster} />}.{" "}
                  {swarm ? "Docker Swarm places the replicas; set them under Configure → Swarm." : "Pick the node(s) it runs on; you can add standbys later on the service page."}
                </Hint>
              </div>
            )}
          </>
        );
      case 2:
        return (
          <>
            {invalid && (
              <div className="mb">
                <Hint tone="bad">
                  <b>Not created:</b> {invalid}
                </Hint>
              </div>
            )}
            <ServiceEditor
              mode="create"
              value={input}
              swarm={swarm}
              environmentId={env?.id}
              onChange={(next) => set({ input: next })}
              basicsState={basicsState}
              facts={facts}
              basics={
                <dl className="dl sm">
                  <dt>Name</dt>
                  <dd className="mono">{basics.name || "—"}</dd>
                  <dt>Environment</dt>
                  <dd>{project && env ? `${project.name} / ${env.name}` : "—"}</dd>
                  <dt>Runs on</dt>
                  <dd>{placed}</dd>
                </dl>
              }
            />
          </>
        );
      default:
        return <Review input={input} name={basics.name} swarm={swarm} facts={facts} nodes={basics.nodes.map((id) => servers.find((s) => s.id === id)?.hostname ?? shortId(id))} deploy={form.deploy} onDeploy={(v) => set({ deploy: v })} />;
    }
  };

  return (
    <>
      <PageHead
        title="New service"
        sub={project && env ? <span className="row wrap" style={{ gap: 6 }}>{project.name} / {env.name} {cluster && <ModeBadge cluster={cluster} />}</span> : "Add a service to an environment of a project."}
        actions={
          <Link to="/templates" className="btn">
            <LayoutGrid className="i" />
            Browse templates
          </Link>
        }
      />
      {loading ? (
        <Skeleton rows={4} />
      ) : error ? (
        <ErrorNote error={error} />
      ) : projects.length === 0 ? (
        <Card>
          <FEmpty icon={<Plus className="i" />} title="No projects yet" action={<Link to="/projects/new" className="btn sm pri">New project</Link>}>
            A service belongs to an environment of a project. Create the project (for example <b>shop</b>) and its environments first.
          </FEmpty>
        </Card>
      ) : (
        <>
          <div className="steps2" role="list" aria-label="Steps">
            {STEPS.map((x, i) => (
              <button
                key={x}
                type="button"
                role="listitem"
                className={`st2 ${i === form.step ? "on" : i < form.step ? "done" : ""}`}
                aria-current={i === form.step ? "step" : undefined}
                disabled={i > form.step && blockers.slice(form.step, i).some(Boolean)}
                onClick={() => set({ step: i })}
              >
                <span className="n">{i < form.step ? "✓" : i + 1}</span>
                <div>
                  <b>{x}</b>
                  <small>{sub[i]}</small>
                </div>
              </button>
            ))}
          </div>
          <div className="wiz">
            <div className="card bd" style={{ minWidth: 0 }}>
              {body()}
            </div>
            <aside className="wiz-side">
              <div className="card">
                <div className="row">
                  <span className="tile" style={{ "--c": kind.color } as CSSProperties}>
                    {kind.icon}
                  </span>
                  <div>
                    <b>{kind.title}</b>
                    <div className="xs faint">{swarm ? "scheduled by Docker Swarm" : "placed on nodes"}</div>
                  </div>
                </div>
                <ul>
                  {GUIDE[input.runtime].map((g) => (
                    <li key={g}>{g}</li>
                  ))}
                </ul>
                <hr style={{ border: 0, borderTop: "1px solid var(--color-line)", margin: "14px 0" }} />
                <dl className="dl sm">
                  <dt>Environment</dt>
                  <dd>{project && env ? `${project.name} / ${env.name}` : "—"}</dd>
                  <dt>Cluster</dt>
                  <dd>{cluster?.name ?? "—"}</dd>
                  <dt>Scheduler</dt>
                  <dd>{cluster ? schedulerOf(cluster) : "—"}</dd>
                </dl>
              </div>
            </aside>
          </div>
          <div className="wizfoot">
            <Link to="/services" className="btn">
              Cancel
            </Link>
            <span className="grow sm muted hide-phone">{blockers[form.step] ? <span className="text-warn">{blockers[form.step]}</span> : `Step ${form.step + 1} of 4`}</span>
            {form.step > 0 && (
              <button type="button" className="btn" onClick={() => set({ step: form.step - 1 })}>
                <ArrowLeft className="i" />
                Back
              </button>
            )}
            {form.step < 3 ? (
              <span title={blockers[form.step] || undefined} className="inline-flex">
                <button type="button" className="btn pri" disabled={!!blockers[form.step]} onClick={() => set({ step: form.step + 1 })}>
                  Continue
                  <ArrowRight className="i" />
                </button>
              </span>
            ) : (
              <span title={blockers[3] || undefined} className="inline-flex">
                <button type="button" className="btn pri" disabled={!!blockers[3] || busy} onClick={() => void submit()}>
                  {busy ? <Loader2 className="i animate-spin" /> : <Rocket className="i" />}
                  {form.deploy ? "Create & deploy" : "Create"}
                </button>
              </span>
            )}
          </div>
        </>
      )}
      {dialog === "project" && <ProjectDrawer onClose={() => setDialog(null)} onCreated={(g) => setForm((f) => ({ ...f, basics: { ...f.basics, project: g.id, environment: "", nodes: [] } }))} />}
      {dialog === "env" && (
        <NewEnvironmentDrawer
          onClose={() => setDialog(null)}
          projectId={basics.project}
          fixedProject
          clusterId={search.cluster}
          fixedCluster={!!search.cluster}
          onCreated={(n) => setForm((f) => ({ ...f, basics: { ...f.basics, project: basics.project, environment: n.id, nodes: [] } }))}
        />
      )}
    </>
  );
}

/** Step 4: the definition as YAML (containers) or unit facts (daemons), and what Forge will do on each node. */
function Review({ input, name, swarm, facts, nodes, deploy, onDeploy }: { input: ServiceInput; name: string; swarm: boolean; facts: ReturnType<typeof serviceFacts>; nodes: string[]; deploy: boolean; onDeploy: (v: boolean) => void }) {
  const yaml = input.runtime === "container" ? `${name}:\n${toComposeYaml(input).replace(/^/gm, "  ")}` : "";
  const plan =
    input.runtime === "container"
      ? swarm
        ? [`docker service create --name ${facts.container} … ${input.image || "<image>"}`, "Docker Swarm schedules the replicas on its nodes"]
        : nodes.length
          ? nodes.map((n) => `${n}: docker pull ${input.image || "<image>"} && docker run -d --name ${facts.container} …`)
          : ["No nodes chosen: nothing runs until you place it on the service page"]
      : nodes.length
        ? [`useradd --system ${facts.user} (no login shell)`, `write ${facts.unit} and ${facts.envFile}`, ...nodes.map((n) => `${n}: systemctl enable --now ${facts.unit}`)]
        : ["No nodes chosen: nothing runs until you place it on the service page"];
  return (
    <div className="yamlsplit">
      <Card title={input.runtime === "container" ? `${name || "service"}.yml` : "Unit"} aside={yaml ? <CopyButton text={yaml} /> : undefined}>
        {yaml ? (
          <pre className="codebox" style={{ margin: 0, maxHeight: 360, overflow: "auto", userSelect: "text" }}>
            {yaml}
          </pre>
        ) : (
          <dl className="dl sm">
            <dt>Unit</dt>
            <dd className="mono">{facts.unit}</dd>
            <dt>User</dt>
            <dd className="mono">{facts.user}</dd>
            <dt>Home</dt>
            <dd className="mono">{facts.home}</dd>
            <dt>Command</dt>
            <dd className="mono">{input.command || "—"}</dd>
          </dl>
        )}
      </Card>
      <Card title="Forge will run">
        <pre className="codebox" style={{ margin: 0, whiteSpace: "pre-wrap", userSelect: "text" }}>
          {plan.join("\n")}
        </pre>
        <div className="setrow mt">
          <div className="grow">
            <b>Deploy now</b>
            <p>Off: create the definition only and deploy later from the service page.</p>
          </div>
          <Toggle on={deploy} onChange={onDeploy} label="Deploy now" />
        </div>
      </Card>
    </div>
  );
}
