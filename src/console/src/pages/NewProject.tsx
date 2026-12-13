// New project (design/plans/mockups/new-project.html), guided form only:
// the project, then its environments, each on a cluster. forge.yml and the
// services table of the mockup are not built yet (ui-replacement.md); services
// are added per environment afterwards.
import { Link, useNavigate } from "@tanstack/react-router";
import { Folder, Layers, Loader2, Plus, Rocket, Trash2 } from "lucide-react";
import { useState } from "react";

import { useClusters, useCreateEnvironment, useProjects, useSaveProject } from "../api/hooks";
import { errorText, useToast } from "../app/toast";
import { useCrumbs } from "../app/crumbs";
import { ColorPicker, PROJECT_NAME, conflict } from "../components/ProjectDialogs";
import { Select } from "../components/ui";
import { Card, Hint, PageHead } from "../components/ui/forge";
import { ModeBadge, ProjectTile, Toggle } from "../components/workloads/bits";

interface EnvRow {
  key: number;
  name: string;
  cluster: string;
  protected: boolean;
}

interface Form {
  name: string;
  owner: string;
  color: string | null;
  description: string;
  envs: EnvRow[];
  nextKey: number;
}

const ENV_NAME = /^[A-Za-z0-9][A-Za-z0-9_.-]{0,99}$/;

/** `/projects/new`: create a project and its environments in one go. */
export function NewProject() {
  const clustersQ = useClusters();
  const clusters = Array.isArray(clustersQ.data) ? clustersQ.data : [];
  const projects = useProjects().data ?? [];
  const saveProject = useSaveProject();
  const createEnv = useCreateEnvironment();
  const toast = useToast();
  const navigate = useNavigate();
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState("");
  const firstCluster = clusters[0]?.id ?? "";
  const [form, setForm] = useState<Form>({
    name: "",
    owner: "",
    color: null,
    description: "",
    envs: [
      { key: 1, name: "production", cluster: "", protected: true },
      { key: 2, name: "staging", cluster: "", protected: false },
    ],
    nextKey: 3,
  });
  useCrumbs([{ label: "Projects", to: "/projects" }, { label: "New project" }]);

  const set = (p: Partial<Form>) => setForm((f) => ({ ...f, ...p }));
  const setEnv = (key: number, p: Partial<EnvRow>) => setForm((f) => ({ ...f, envs: f.envs.map((e) => (e.key === key ? { ...e, ...p } : e)) }));
  // An environment with no cluster picked uses the first cluster (derived, so a late cluster list still fills it).
  const clusterOfRow = (e: EnvRow) => e.cluster || firstCluster;
  const name = form.name.trim();
  const nameOk = PROJECT_NAME.test(name);
  const taken = projects.some((p) => p.name === name);
  const envNames = form.envs.map((e) => e.name.trim());
  const envIssue = form.envs.find((e) => !ENV_NAME.test(e.name.trim()))
    ? "Every environment needs a name (letters, digits, dot, dash, underscore)."
    : new Set(envNames).size !== envNames.length
      ? "Environment names must be different."
      : form.envs.some((e) => !clusterOfRow(e))
        ? "Every environment needs a cluster."
        : "";
  const issue = !name ? "Name the project." : !nameOk ? "Project names use lower-case letters, digits and dashes." : taken ? "A project with this name already exists." : envIssue;

  const submit = async () => {
    if (issue) return;
    setBusy(true);
    setErr("");
    let projectId: string;
    try {
      const p = await saveProject.mutateAsync({ name, description: form.description.trim(), owner: form.owner.trim() || null, color: form.color });
      projectId = p?.id ?? "";
    } catch (e) {
      setErr(conflict(e) ? "A project with this name already exists." : errorText(e));
      setBusy(false);
      return;
    }

    // Environments one by one; a failure keeps the project and says which ones are missing.
    const failed: string[] = [];
    for (const e of form.envs) {
      try {
        await createEnv.mutateAsync({ name: e.name.trim(), cluster_id: clusterOfRow(e), project_id: projectId, protected: e.protected });
      } catch (x) {
        failed.push(`${e.name}: ${conflict(x) ? "name already used in that cluster" : errorText(x)}`);
      }
    }
    setBusy(false);
    if (failed.length) toast(`Project ${name} created, but not every environment: ${failed.join("; ")}`, "error");
    else toast(`Project ${name} created with ${form.envs.length} environment${form.envs.length === 1 ? "" : "s"}`);
    if (projectId) void navigate({ to: "/projects/$projectId", params: { projectId } });
    else void navigate({ to: "/projects" });
  };

  const usedClusters = [...new Set(form.envs.map(clusterOfRow).filter(Boolean))];
  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        void submit();
      }}
    >
      <PageHead
        title="New project"
        sub="Describe the application once, then its environments. Services are added to each environment next."
        info={<p>A <b>project</b> is your application. Each <b>environment</b> (production, staging…) lives in one cluster and holds that stage's services. Protected environments ask for MFA before their protection is turned off.</p>}
      />
      <div className="split">
        <div className="col" style={{ gap: 14 }}>
          <Card title="Project" icon={<span className="hd-ic"><Folder className="i" /></span>}>
            <div className="grid g2">
              <div className="field">
                <label htmlFor="np-name">Name</label>
                <input id="np-name" className="input mono" autoFocus required maxLength={63} value={form.name} onChange={(e) => set({ name: e.target.value.toLowerCase() })} placeholder="workpilot" spellCheck={false} aria-invalid={!!name && (!nameOk || taken)} />
                <span className="help">{taken ? <span className="text-bad">Already taken.</span> : "Lower-case letters, digits and dashes."}</span>
              </div>
              <div className="field">
                <label htmlFor="np-owner">Owner team</label>
                <input id="np-owner" className="input" maxLength={100} value={form.owner} onChange={(e) => set({ owner: e.target.value })} placeholder="Team WorkPilot" />
              </div>
            </div>
            <div className="field">
              <label htmlFor="np-desc">Description</label>
              <input id="np-desc" className="input" maxLength={500} value={form.description} onChange={(e) => set({ description: e.target.value })} placeholder="Work management app" />
            </div>
            <div className="field" style={{ margin: 0 }}>
              <span className="flabel">Colour</span>
              <ColorPicker value={form.color} onChange={(color) => set({ color })} />
            </div>
          </Card>
          <Card title="Environments" icon={<span className="hd-ic"><Layers className="i" /></span>}>
            {clustersQ.isError && <Hint tone="bad">Clusters could not be loaded: {errorText(clustersQ.error)}</Hint>}
            {!clustersQ.isLoading && !clustersQ.isError && clusters.length === 0 && (
              <Hint tone="warn">
                There is no cluster yet. <Link to="/clusters/new">Create a cluster</Link> first: every environment lives in one.
              </Hint>
            )}
            {form.envs.map((e) => (
              <div key={e.key} className="setrow">
                <div className="grow row" style={{ gap: 8 }}>
                  <Layers className="i faint" />
                  <input className="input mono" style={{ maxWidth: 200 }} aria-label="Environment name" value={e.name} maxLength={100} onChange={(x) => setEnv(e.key, { name: x.target.value })} spellCheck={false} />
                </div>
                <div style={{ minWidth: 200 }}>
                  <Select aria-label={`Cluster of ${e.name || "environment"}`} value={clusterOfRow(e)} onChange={(x) => setEnv(e.key, { cluster: x.target.value })} disabled={!clusters.length}>
                    {!clusters.length && <option value="">No clusters</option>}
                    {clusters.map((c) => (
                      <option key={c.id} value={c.id}>
                        {`${c.name} · ${c.mode === "swarm" ? "swarm" : "native"}`}
                      </option>
                    ))}
                  </Select>
                </div>
                <label className="row sm" style={{ gap: 6 }}>
                  <Toggle on={e.protected} onChange={(v) => setEnv(e.key, { protected: v })} label={`Protect ${e.name || "environment"}`} />
                  Protected
                </label>
                <button type="button" className="btn sm ghost" aria-label={`Remove ${e.name || "environment"}`} disabled={form.envs.length <= 1} title={form.envs.length <= 1 ? "A project needs at least one environment here; add more later" : undefined} onClick={() => set({ envs: form.envs.filter((x) => x.key !== e.key) })}>
                  <Trash2 className="i" />
                </button>
              </div>
            ))}
            <button type="button" className="btn sm mt" onClick={() => setForm((f) => ({ ...f, envs: [...f.envs, { key: f.nextKey, name: "", cluster: "", protected: false }], nextKey: f.nextKey + 1 }))}>
              <Plus className="i" />
              Add environment
            </button>
          </Card>
        </div>
        <div className="col" style={{ position: "sticky", top: 76 }}>
          <Card title="Summary">
            <div className="row mb">
              <ProjectTile project={{ name: name || "?", color: form.color }} />
              <div style={{ minWidth: 0 }}>
                <b className="trunc" style={{ display: "block" }}>{name || "unnamed"}</b>
                <div className="xs faint trunc">{form.owner || "No owner"}</div>
              </div>
            </div>
            <dl className="dl">
              <dt>Environments</dt>
              <dd>{form.envs.length}</dd>
              <dt>Protected</dt>
              <dd>{form.envs.filter((e) => e.protected).map((e) => e.name).join(", ") || "—"}</dd>
              <dt>Clusters</dt>
              <dd>
                {usedClusters.length
                  ? usedClusters.map((id) => {
                      const c = clusters.find((x) => x.id === id);
                      return (
                        <div key={id} className="row" style={{ gap: 6 }}>
                          {c?.name ?? id} <ModeBadge cluster={c} />
                        </div>
                      );
                    })
                  : "—"}
              </dd>
            </dl>
            <div className="mt">
              {issue ? <Hint tone="warn">{issue}</Hint> : <Hint>Creates the project and {form.envs.length} environment{form.envs.length === 1 ? "" : "s"}. Nothing is deployed until you add services.</Hint>}
            </div>
            {err && (
              <div className="mt">
                <Hint tone="bad">{err}</Hint>
              </div>
            )}
          </Card>
        </div>
      </div>
      <div className="row mt">
        <Link to="/projects" className="btn">
          Cancel
        </Link>
        <span className="grow" />
        <span title={issue || undefined} className="inline-flex">
          <button type="submit" className="btn pri" disabled={!!issue || busy}>
            {busy ? <Loader2 className="i animate-spin" /> : <Rocket className="i" />}
            Create project
          </button>
        </span>
      </div>
    </form>
  );
}
