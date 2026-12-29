import { Link, useSearch } from "@tanstack/react-router";
import { ChevronRight, Loader2, Lock, Rocket, Save } from "lucide-react";
import { useEffect, useState } from "react";

import { useServers } from "../api/hooks";
import { type ContainerForm, useCreateContainer } from "../api/stacks";
import { nodeName, type Job } from "../api/types";
import { errorText, useToast } from "../app/toast";
import { useEnvironmentChoices } from "../components/stacks/CreateStack";
import { useMfaRetry } from "../components/stacks/parts";
import { FormField } from "../components/service-editor/parts";
import { ImageInput } from "../components/versions/ImageInput";
import { NAME, blankDraft, type KV, type PortRow, type VolRow, draftProblems, toContainerForm } from "../components/stacks/containerDraft";
import { Created, Crumb, Line, Rows, Section, small } from "../components/stacks/NewContainerParts";
import { useForm } from "../lib/useForm";
import { ActionBar, Badge, Button, Field, Input, PageHeader, Select, SecretInput } from "../components/ui";
import { shortId } from "../lib/shortId";


/**
 * New container (`/stacks/new-container`): one image as a compose stack of
 * kind `container`. `?node=` and `?environment=` preselect the target.
 */
export function NewContainer() {
  const search = useSearch({ from: "/stacks/new-container" });
  const toast = useToast();
  const servers = (useServers().data ?? []).filter((s) => s.status !== "revoked");
  const [d, set] = useForm(() => blankDraft(search.node ?? "", search.environment ?? ""));
  const { serverId, ns, name, image, command, entrypoint, ports, env, volumes, labels, restart, cpus, memory, network, hcTest, hcInterval, expose, dir, start } = d;
  const choices = useEnvironmentChoices(serverId);
  const [result, setResult] = useState<{ id: string; name: string; jobs: Job[] }>();
  const create = useCreateContainer();
  const mfa = useMfaRetry();

  useEffect(() => {
    if (ns && choices.list.some((n) => n.id === ns)) return;
    const pick = choices.list.find((n) => n.id === choices.server?.environment_id) ?? choices.list[0];
    if (pick) set({ ns: pick.id });
  }, [choices.list, choices.server, ns, set]);

  const problems = draftProblems(d);

  const ready = !!serverId && !!ns && NAME.test(name) && image.trim().length > 0 && problems.length === 0;

  const submit = async () => {
    const container = toContainerForm(d);
    try {
      const r = await mfa(() => create.mutateAsync({ environment_id: ns, server_id: serverId, dir: dir.trim() || undefined, start, container }));
      toast(start ? `Creating ${r.stack.name}; following the job` : `Saved ${r.stack.name}`);
      setResult({ id: r.stack.id, name: r.stack.name, jobs: r.jobs });
    } catch (e) {
      toast(errorText(e), "error");
    }
  };

  const hostOf = (id: string) => {
    const s = servers.find((x) => x.id === id);
    return s ? nodeName(s) : shortId(id) || "node";
  };

  if (result) return <Created result={result} hostOf={hostOf} />;

  const missing = [!serverId && "node", !ns && "environment", !NAME.test(name) && (name ? "valid name" : "name"), !image.trim() && "image"].filter((x): x is string => !!x);
  const why = missing.length ? `Missing: ${missing.join(", ")}` : problems.length ? "Fix the problems listed above" : undefined;
  const envName = choices.list.find((n) => n.id === ns)?.name;
  const stackName = name.trim().toLowerCase();
  const folder = dir.trim() || `/opt/forge/stacks/${envName ?? "<environment>"}/${stackName || "<name>"}`;
  const advancedSet = labels.length > 0 || !!dir.trim();
  const nodeLabel = serverId ? hostOf(serverId) : undefined;

  return (
    <form
      className="flex min-h-full flex-col"
      onSubmit={(e) => {
        e.preventDefault();
        if (ready) void submit();
      }}
    >
      <Crumb current="New container" />
      <PageHeader title="New container" description="Runs one image as a single-service compose stack. Ports bind to the node's internal address unless marked public." />
      <div className="grid flex-1 items-start gap-6 lg:grid-cols-[minmax(0,1fr)_16rem] xl:grid-cols-[minmax(0,1fr)_18rem]">
        <div className="min-w-0 space-y-4">
          <Section title="Basics" note="Required">
            <div className="grid gap-3 sm:grid-cols-2">
              <Field label="Node">
                <Select value={serverId} onChange={(e) => set({ serverId: e.target.value })} required>
                  <option value="">Select a node</option>
                  {servers.map((s) => (
                    <option key={s.id} value={s.id}>
                      {nodeName(s)}
                    </option>
                  ))}
                </Select>
              </Field>
              <Field label="Environment" hint="The Forge environment that owns the stack.">
                <Select value={ns} onChange={(e) => set({ ns: e.target.value })} required>
                  <option value="">Select an environment</option>
                  {choices.list.map((n) => (
                    <option key={n.id} value={n.id}>
                      {n.name} · {choices.clusterName(n.cluster_id)}
                    </option>
                  ))}
                </Select>
              </Field>
              <Field label="Name" hint="Also the stack name (lower-cased).">
                <Input value={name} onChange={(e) => set({ name: e.target.value })} placeholder="web" maxLength={63} required />
              </Field>
              <div className="sm:col-span-2">
                <FormField label="Image" hint="registry/name:tag, for example nginx:1.27-alpine.">
                  {(id) => <ImageInput id={id} image={image} onChange={(image) => set({ image })} environment={ns || undefined} />}
                </FormField>
              </div>
            </div>
          </Section>

          <Section title="Networking">
            <Rows
              label="Ports"
              rows={ports}
              onChange={(ports: PortRow[]) => set({ ports })}
              blank={{ container: "", host: "", protocol: "tcp", public: false }}
              hint="host → container. Internal binds to the node's cluster address (or loopback); public listens on every interface."
              empty="No ports published; the container is reachable only on its compose network."
              render={(p, set, i) => (
                <>
                  <Input className={`w-24 ${small}`} inputMode="numeric" placeholder="host" aria-label={`Host port ${i + 1}`} title="Host port (blank: same as container)" value={p.host} onChange={(e) => set({ host: e.target.value })} />
                  <span className="text-faint">→</span>
                  <Input className={`w-24 ${small}`} inputMode="numeric" placeholder="container" aria-label={`Container port ${i + 1}`} value={p.container} onChange={(e) => set({ container: e.target.value })} />
                  <Select className={`w-20 ${small}`} value={p.protocol} onChange={(e) => set({ protocol: e.target.value === "udp" ? "udp" : "tcp" })} aria-label={`Protocol ${i + 1}`}>
                    <option value="tcp">tcp</option>
                    <option value="udp">udp</option>
                  </Select>
                  <div role="radiogroup" aria-label={`Exposure ${i + 1}`} className="flex rounded-md border border-line p-0.5 text-xs">
                    {(["internal", "public"] as const).map((k) => (
                      <button
                        key={k}
                        type="button"
                        role="radio"
                        aria-checked={p.public === (k === "public")}
                        onClick={() => set({ public: k === "public" })}
                        className={`rounded px-2 py-0.5 ${p.public === (k === "public") ? (k === "public" ? "bg-warn-soft text-warn" : "bg-accent-soft text-accent") : "text-muted"}`}
                      >
                        {k}
                      </button>
                    ))}
                  </div>
                  <span className="flex-1" />
                </>
              )}
            />
            <div className="grid gap-3 sm:grid-cols-2">
              <Field label="Expose via Nginx" hint="Marks the first TCP port for a Site; create it later from the stack page.">
                <Select value={expose} onChange={(e) => set({ expose: e.target.value as "" | "http" | "https" })}>
                  <option value="">Not exposed</option>
                  <option value="http">http</option>
                  <option value="https">https</option>
                </Select>
              </Field>
              <Field label="Network" hint="Blank uses the stack's default network.">
                <Input placeholder="stack default" value={network} onChange={(e) => set({ network: e.target.value })} className="font-mono text-xs" />
              </Field>
            </div>
          </Section>

          <Section title="Configuration">
            <Rows
              label="Environment variables"
              rows={env}
              onChange={(env: KV[]) => set({ env })}
              blank={{ key: "", value: "" }}
              hint={
                <span className="inline-flex items-center gap-1">
                  <Lock className="size-3 shrink-0" /> Stored sealed in the stack's .env and referenced as ${"{KEY}"}; values are not shown again.
                </span>
              }
              empty="No variables; the image defaults apply."
              render={(r, set, i) => (
                <>
                  <Input className={`w-48 font-mono ${small}`} placeholder="KEY" aria-label={`Variable ${i + 1}`} value={r.key} onChange={(e) => set({ key: e.target.value })} />
                  <SecretInput className={`min-w-0 flex-1 font-mono ${small}`} placeholder="value" aria-label={`Value ${i + 1}`} value={r.value} onChange={(e) => set({ value: e.target.value })} />
                </>
              )}
            />
            <Rows
              label="Volumes"
              rows={volumes}
              onChange={(volumes: VolRow[]) => set({ volumes })}
              blank={{ source: "", target: "", read_only: false }}
              hint="A volume name (data) or a host path inside an approved folder → path in the container."
              empty="No volumes; data written in the container is lost when it is recreated."
              render={(v, set, i) => (
                <>
                  <Input className={`min-w-0 flex-1 font-mono ${small}`} placeholder="data or /srv/app" aria-label={`Volume source ${i + 1}`} value={v.source} onChange={(e) => set({ source: e.target.value })} />
                  <span className="text-faint">→</span>
                  <Input className={`min-w-0 flex-1 font-mono ${small}`} placeholder="/var/lib/app" aria-label={`Volume target ${i + 1}`} value={v.target} onChange={(e) => set({ target: e.target.value })} />
                  <label className="flex shrink-0 items-center gap-1 text-xs text-muted">
                    <input type="checkbox" checked={v.read_only} onChange={(e) => set({ read_only: e.target.checked })} /> read-only
                  </label>
                </>
              )}
            />
            <div className="grid gap-3 sm:grid-cols-2">
              <Field label="Command (optional)">
                <Input value={command} onChange={(e) => set({ command: e.target.value })} placeholder="image default" className="font-mono text-xs" />
              </Field>
              <Field label="Entrypoint (optional)">
                <Input value={entrypoint} onChange={(e) => set({ entrypoint: e.target.value })} placeholder="image default" className="font-mono text-xs" />
              </Field>
            </div>
          </Section>

          <Section title="Resources & health" note="Blank means no limit and no health check.">
            <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
              <Field label="Restart">
                <Select value={restart} onChange={(e) => set({ restart: e.target.value as ContainerForm["restart"] })}>
                  <option value="unless-stopped">unless-stopped</option>
                  <option value="always">always</option>
                  <option value="on-failure">on-failure</option>
                  <option value="no">no</option>
                </Select>
              </Field>
              <Field label="CPUs">
                <Input inputMode="decimal" placeholder="no limit" value={cpus} onChange={(e) => set({ cpus: e.target.value })} className="font-mono text-xs tabular-nums" />
              </Field>
              <Field label="Memory (MiB)">
                <Input inputMode="numeric" placeholder="no limit" value={memory} onChange={(e) => set({ memory: e.target.value })} className="font-mono text-xs tabular-nums" />
              </Field>
            </div>
            <div className="grid gap-3 sm:grid-cols-[minmax(0,1fr)_8rem]">
              <Field label="Health check (optional)">
                <Input placeholder="curl -fsS http://localhost/ || exit 1" value={hcTest} onChange={(e) => set({ hcTest: e.target.value })} className="font-mono text-xs" />
              </Field>
              <Field label="Interval" hint={hcTest.trim() ? undefined : "Set a health check first."}>
                <Input value={hcInterval} onChange={(e) => set({ hcInterval: e.target.value })} disabled={!hcTest.trim()} className="font-mono text-xs" />
              </Field>
            </div>
          </Section>

          <details open={advancedSet || undefined} className="group overflow-hidden rounded-lg border border-line bg-panel shadow-sm">
            <summary className="flex cursor-pointer list-none items-center gap-1.5 bg-panel-2 px-4 py-2 text-sm-dense font-semibold select-none group-open:border-b group-open:border-line">
              <ChevronRight className="size-3.5 text-faint transition-transform group-open:rotate-90" />
              Advanced
              <span className="text-2xs font-normal text-faint">Labels, folder</span>
            </summary>
            <div className="space-y-3 p-4">
              <Rows
                label="Labels"
                rows={labels}
                onChange={(labels: KV[]) => set({ labels })}
                blank={{ key: "", value: "" }}
                empty="No labels."
                render={(r, set, i) => (
                  <>
                    <Input className={`w-56 font-mono ${small}`} placeholder="com.example.team" aria-label={`Label ${i + 1}`} value={r.key} onChange={(e) => set({ key: e.target.value })} />
                    <Input className={`min-w-0 flex-1 font-mono ${small}`} placeholder="value" aria-label={`Label value ${i + 1}`} value={r.value} onChange={(e) => set({ value: e.target.value })} />
                  </>
                )}
              />
              <Field label="Folder (optional)" hint="Default: /opt/forge/stacks/<environment>/<name>">
                <Input value={dir} onChange={(e) => set({ dir: e.target.value })} className="font-mono text-xs" />
              </Field>
            </div>
          </details>

          {problems.length > 0 && (
            <ul role="alert" className="space-y-0.5 rounded-md bg-bad-soft px-3 py-2 text-xs text-bad">
              {problems.map((p) => (
                <li key={p}>{p}</li>
              ))}
            </ul>
          )}
        </div>

        <aside aria-label="Summary" className="min-w-0 overflow-hidden rounded-lg border border-line bg-panel shadow-sm lg:sticky lg:top-4">
          <h2 className="border-b border-line bg-panel-2 px-4 py-2 text-2xs font-semibold tracking-wider text-faint uppercase">Summary</h2>
          <dl className="space-y-1 px-4 py-3 text-xs">
            <Line k="Stack">
              <span className="font-mono text-2xs" title={stackName || undefined}>
                {stackName || "—"}
              </span>
            </Line>
            <Line k="Node">
              <span title={nodeLabel}>{nodeLabel ?? "—"}</span>
            </Line>
            <Line k="Env">
              <span title={envName}>{envName ?? "—"}</span>
            </Line>
            <Line k="Image">
              <span className="font-mono text-2xs" title={image.trim() || undefined}>
                {image.trim() || "—"}
              </span>
            </Line>
            <Line k="Folder">
              <span className="font-mono text-2xs" title={folder}>
                {folder}
              </span>
            </Line>
            <Line k="Ports">
              {ports.length === 0 ? (
                "—"
              ) : (
                <span className="flex flex-wrap gap-1">
                  {ports.map((p, i) => (
                    <Badge key={i} tone={p.public ? "warn" : "muted"}>
                      <span className="font-mono text-2xs tabular-nums">
                        {p.host || p.container || "?"}→{p.container || "?"}/{p.protocol}
                      </span>
                    </Badge>
                  ))}
                </span>
              )}
            </Line>
            <Line k="Expose">{expose || "—"}</Line>
            <Line k="Env vars">
              <span className="tabular-nums">{env.length || "—"}</span>
            </Line>
            <Line k="Volumes">
              <span className="tabular-nums">{volumes.length || "—"}</span>
            </Line>
            <Line k="Restart">
              <span className="font-mono text-2xs">{restart}</span>
            </Line>
            <Line k="Limits">
              <span className="font-mono text-2xs tabular-nums">{cpus || memory ? `${cpus ? `${cpus} CPU` : "—"} · ${memory ? `${memory} MiB` : "—"}` : "—"}</span>
            </Line>
          </dl>
          {missing.length > 0 && <p className="mx-4 mb-3 text-2xs text-warn">Still needed: {missing.join(", ")}.</p>}
        </aside>
      </div>

      <ActionBar note={why ? <span className="text-warn">{why}</span> : "Forge saves it as a compose stack; edit it later like any other stack."}>
        <label className="flex items-center gap-1.5 text-sm-dense" title="Unticked: save the stack without deploying it.">
          <input type="checkbox" checked={start} onChange={(e) => set({ start: e.target.checked })} /> Start now
        </label>
        <Link to="/stacks">
          <Button type="button" variant="ghost">
            Cancel
          </Button>
        </Link>
        <span title={why} className="inline-flex">
          <Button type="submit" variant="primary" disabled={!ready || create.isPending}>
            {create.isPending ? <Loader2 className="size-4 animate-spin" /> : start ? <Rocket className="size-4" /> : <Save className="size-4" />}
            {start ? "Create and start" : "Create"}
          </Button>
        </span>
      </ActionBar>
    </form>
  );
}
