/**
 * Agents panel (GitHub issue #4): each node's agent version against the
 * control plane's, Update per node, a canary rollout in batches
 * (`agent.rollout`), and automatic updates inside a weekly UTC window.
 * Updates run as `agent.update` jobs (MFA-guarded); a node whose new agent
 * does not come back restores the previous one by itself. Step-up (403
 * `step_up_required`) is handled by the API client, which retries once.
 */
import { Link } from "@tanstack/react-router";
import { CircleArrowUp, Loader2, RefreshCw } from "lucide-react";
import { useMemo, useState, type ReactNode } from "react";

import { ISSUE_TEXT, useAgentVersions, useStartAgentRollout, useUpdateAgents, type AgentVersionRow } from "../../api/agentUpdates";
import { useClusters, useJob, useJobs, useServers } from "../../api/hooks";
import { errorText, useToast } from "../../app/toast";
import { JobDetail } from "../JobsDrawer";
import { isActive } from "../jobMeta";
import { Badge, Button, Field, Input, Meter, Modal, Status, ago, short, time } from "../ui";
import { Card } from "../ui/forge";
import { AgentsTable } from "./AgentsTable";
import { AutoUpdateCard } from "./AutoUpdateCard";
import { Problem } from "./Problem";
import { eligible, issueList, nodeLabel } from "./agentRow";
import { clampBatch } from "./batch";

// ------------------------------------------------------------------ data

type Rec = Record<string, unknown>;
const rec = (v: unknown): Rec => (v && typeof v === "object" && !Array.isArray(v) ? (v as Rec) : {});
const str = (v: unknown): string => (typeof v === "string" ? v : "");
const optStr = (v: unknown): string | null => (typeof v === "string" && v ? v : null);
const num = (v: unknown): number | null => (typeof v === "number" && Number.isFinite(v) ? v : null);


const REINSTALL_GUIDE = "https://forge.orbyntech.com/docs/guides/add-nodes/";

// ------------------------------------------------------------------ panel

export function AgentUpdates() {
  const toast = useToast();
  const q = useAgentVersions();
  const jobs = useJobs().data;
  const servers = useServers().data;
  const clusterList = useClusters().data;
  const [rolloutOpen, setRolloutOpen] = useState(false);
  const [startedJob, setStartedJob] = useState<string>();
  const [detail, setDetail] = useState<string>();

  const update = useUpdateAgents({
    onSuccess: (r) => {
      const ok = Array.isArray(r?.jobs) ? r.jobs.length : 0;
      const refused = Array.isArray(r?.refused) ? r.refused : [];
      toast(`${ok} agent update${ok === 1 ? "" : "s"} started${refused.length ? ` · ${refused.length} refused: ${refused[0]?.error ?? ""}` : ""}`, refused.length ? "error" : undefined);
    },
    onError: (e) => toast(errorText(e), "error"),
  });

  const v = q.data;
  const nodes = useMemo(() => v?.nodes ?? [], [v]);
  const names = useMemo(() => new Map(nodes.map((n) => [n.id, nodeLabel(n)])), [nodes]);
  const clusters = useMemo(() => {
    const byId = new Map((clusterList ?? []).map((c) => [c.id, c]));
    return new Map(
      (Array.isArray(servers) ? servers : []).flatMap((n) => {
        const c = n.cluster_id ? byId.get(n.cluster_id) : undefined;
        return c ? [[n.id, c] as const] : [];
      }),
    );
  }, [servers, clusterList]);
  const ready = nodes.filter(eligible);
  const outdated = nodes.filter((n) => n.outdated);
  // The rollout to follow: one started here, else any rollout still running.
  const running = (Array.isArray(jobs) ? jobs : []).find((j) => j.kind === "agent.rollout" && isActive(j));
  const followId = startedJob ?? running?.id;

  return (
    <div className="mb-4 space-y-4">
      {followId && (
        <Card flush>
          <RolloutProgress jobId={followId} names={names} onDetails={setDetail} onDismiss={startedJob ? () => setStartedJob(undefined) : undefined} />
        </Card>
      )}
      {q.isError && v && <Problem error={q.error} />}
      <AgentsTable
        rows={nodes}
        clusters={clusters}
        target={v?.target ?? ""}
        sub={v ? `Version on offer: ${v.target || "—"}${v.server && v.server !== v.target ? ` (server ${v.server})` : ""}. An agent that does not reconnect goes back to its old version.` : "Each node's agent and whether it can update."}
        aside={
          <>
            <Button onClick={() => void q.refetch()} disabled={q.isFetching} title="Refresh" aria-label="Refresh">
              <RefreshCw className={`size-4 ${q.isFetching ? "animate-spin" : ""}`} />
            </Button>
            <Button
              variant={ready.length ? "primary" : undefined}
              disabled={!outdated.length}
              title={ready.length ? "Roll the new agent out in batches, canary first" : outdated.length ? "No outdated node can update itself now; open to see why" : "Every agent is current"}
              onClick={() => setRolloutOpen(true)}
            >
              <CircleArrowUp className="size-4" /> {ready.length ? `Update ${ready.length} agent${ready.length === 1 ? "" : "s"}` : "Update agents"}
            </Button>
          </>
        }
        loading={q.isLoading}
        error={q.isError && !v ? q.error : null}
        updating={update.isPending ? (update.variables?.[0] ?? "") : null}
        onUpdate={(id) => update.mutate([id])}
      />

      <AutoUpdateCard onJob={setDetail} />

      {rolloutOpen && (
      <RolloutDialog
        open={rolloutOpen}
        onOpenChange={setRolloutOpen}
        target={v?.target ?? ""}
        nodes={outdated}
        onStarted={(id) => setStartedJob(id)}
        names={names}
        onDetails={setDetail}
      />
      )}
      <Modal open={!!detail} onOpenChange={(o) => !o && setDetail(undefined)} title="Job" wide>
        {detail && <JobDetail id={detail} onNavigate={() => setDetail(undefined)} />}
      </Modal>
    </div>
  );
}

// ------------------------------------------------------------------ rollout

function RolloutDialog({
  open,
  onOpenChange,
  target,
  nodes,
  onStarted,
  names,
  onDetails,
}: {
  open: boolean;
  onOpenChange: (o: boolean) => void;
  target: string;
  nodes: AgentVersionRow[];
  onStarted: (jobId: string) => void;
  names: Map<string, string>;
  onDetails: (jobId: string) => void;
}) {
  const toast = useToast();
  // Unticked ids; every other node that will update is selected (so new
  // outdated nodes start ticked).
  const [off, setOff] = useState<Set<string>>(new Set());
  const willUpdate = nodes.filter(eligible);
  const reinstall = nodes.filter((n) => n.verdict === "needs_reinstall");
  const offline = nodes.filter((n) => n.verdict === "offline");
  const [batchText, setBatchText] = useState("1");
  const [started, setStarted] = useState<string>();
  const batch = clampBatch(Number(batchText));
  const picked = willUpdate.filter((n) => !off.has(n.id));
  const batches = picked.length ? Math.ceil(picked.length / batch) : 0;

  const start = useStartAgentRollout({
    onSuccess: (r) => {
      const id = r?.job?.id;
      const n = num(r?.nodes) ?? picked.length;
      const b = num(r?.batches) ?? batches;
      toast(`Rollout started: ${n} node${n === 1 ? "" : "s"} in ${b} batch${b === 1 ? "" : "es"}`);
      if (id) {
        setStarted(id);
        onStarted(id);
      }
    },
  });

  const close = (o: boolean) => {
    onOpenChange(o);
    if (!o) {
      setStarted(undefined);
      start.reset();
      setOff(new Set());
    }
  };
  const progressId = started;

  return (
    <Modal open={open} onOpenChange={close} title="Update agents" description={target ? `Update outdated agents to ${target}.` : undefined} wide>
      {progressId ? (
        <div className="space-y-3">
          <div className="-mx-5 border-t border-line">
            <RolloutProgress jobId={progressId} names={names} onDetails={(id) => { close(false); onDetails(id); }} />
          </div>
          <p className="text-xs text-muted">You can close this dialog; the rollout keeps running and its progress stays on the Forge updates page.</p>
          <div className="flex justify-end">
            <Button onClick={() => close(false)}>Close</Button>
          </div>
        </div>
      ) : (
        <div className="space-y-3">
          <div className="rounded-md border border-line">
            <div className="flex items-center justify-between gap-2 border-b border-line bg-panel-2 px-3 py-1.5 text-xs text-muted">
              <label className="inline-flex items-center gap-2">
                <input
                  type="checkbox"
                  className="accent-accent"
                  checked={willUpdate.length > 0 && !willUpdate.some((n) => off.has(n.id))}
                  ref={(el) => {
                    if (el) {
                      const unticked = willUpdate.filter((n) => off.has(n.id)).length;
                      el.indeterminate = unticked > 0 && unticked < willUpdate.length;
                    }
                  }}
                  onChange={(e) => setOff(e.target.checked ? new Set() : new Set(willUpdate.map((n) => n.id)))}
                  aria-label="Select all nodes that will update"
                />
                Will update
              </label>
              <span className="font-mono text-2xs tabular-nums">
                {picked.length} of {willUpdate.length}
              </span>
            </div>
            <ul className="max-h-56 divide-y divide-line overflow-y-auto">
              {willUpdate.map((n) => (
                <li key={n.id}>
                  <label className="flex min-w-0 cursor-pointer items-center gap-2 px-3 py-1.5 text-sm-dense hover:bg-panel-2">
                    <input
                      type="checkbox"
                      className="accent-accent"
                      checked={!off.has(n.id)}
                      onChange={(e) =>
                        setOff((s) => {
                          const next = new Set(s);
                          if (e.target.checked) next.delete(n.id);
                          else next.add(n.id);
                          return next;
                        })
                      }
                    />
                    <span className="min-w-0 flex-1 truncate" title={nodeLabel(n)}>
                      {nodeLabel(n)}
                    </span>
                    {n.verdict === "unknown" && (
                      <span title="An older agent that does not report whether it can update itself; the node decides">
                        <Badge>not checked</Badge>
                      </span>
                    )}
                    {n.warnings.includes("ephemeral_container") && (
                      <span title={ISSUE_TEXT.ephemeral_container}>
                        <Badge tone="warn">until recreated</Badge>
                      </span>
                    )}
                    <span className="shrink-0 font-mono text-2xs text-muted tabular-nums">
                      {n.agent_version || "unknown"} → {target || "—"}
                    </span>
                  </label>
                </li>
              ))}
              {!willUpdate.length && <li className="px-3 py-3 text-center text-xs text-muted">No outdated node can update itself now.</li>}
            </ul>
          </div>

          {willUpdate.some((n) => n.warnings.includes("ephemeral_container")) && (
            <p className="rounded-md bg-warn-soft px-2.5 py-1.5 text-xs text-warn">
              Some nodes run in containers whose agent comes from the image: the update lasts until the container is recreated. Update the image too.
            </p>
          )}

          {reinstall.length > 0 && (
            <NodeGroup title="Needs reinstall" count={reinstall.length}>
              {reinstall.map((n) => (
                <li key={n.id} className="flex min-w-0 items-start gap-2 px-3 py-1.5 text-sm-dense">
                  <span className="min-w-0 flex-1">
                    <span className="block truncate" title={nodeLabel(n)}>
                      {nodeLabel(n)}
                    </span>
                    <span className="block text-xs text-muted">{issueList(n.reasons)}</span>
                  </span>
                  <span className="shrink-0 font-mono text-2xs text-muted tabular-nums">{n.agent_version || "unknown"}</span>
                </li>
              ))}
              <li className="px-3 py-1.5 text-xs text-muted">
                Run the node installer again on these nodes:{" "}
                <a className="text-accent hover:underline" href={REINSTALL_GUIDE} target="_blank" rel="noreferrer">
                  Add nodes
                </a>
                .
              </li>
            </NodeGroup>
          )}

          {offline.length > 0 && (
            <NodeGroup title="Offline (skipped)" count={offline.length}>
              {offline.map((n) => (
                <li key={n.id} className="flex min-w-0 items-center gap-2 px-3 py-1.5 text-sm-dense">
                  <span className="min-w-0 flex-1 truncate" title={nodeLabel(n)}>
                    {nodeLabel(n)}
                  </span>
                  <span className="shrink-0 font-mono text-2xs text-muted tabular-nums">{n.agent_version || "unknown"}</span>
                </li>
              ))}
              <li className="px-3 py-1.5 text-xs text-muted">Start another rollout once they are online.</li>
            </NodeGroup>
          )}

          <div className="grid gap-3 sm:grid-cols-[8rem_1fr]">
            <Field label="Batch size">
              <Input type="number" min={1} max={100} value={batchText} onChange={(e) => setBatchText(e.target.value)} onBlur={() => setBatchText(String(batch))} />
            </Field>
            <p className="text-xs text-faint sm:pt-6">
              The first batch is the canary. The next batch starts only when every node in this one is back on the new version or was skipped; the first failure stops the rollout.
            </p>
          </div>

          <div className="text-xs text-muted">
            <div className="mb-1 font-medium text-fg">What happens</div>
            <ol className="list-decimal space-y-0.5 pl-4">
              <li>
                {picked.length} node{picked.length === 1 ? "" : "s"} in <span className="font-mono tabular-nums">{batches}</span> batch{batches === 1 ? "" : "es"} of up to{" "}
                <span className="font-mono tabular-nums">{batch}</span>; each node downloads and verifies the signed agent.
              </li>
              <li>Each agent restarts; jobs and terminals on that node pause for a few seconds.</li>
              <li>A node that does not reconnect on the new version rolls back by itself, and the rollout stops there.</li>
              <li>A node that goes offline or turns out unable to update itself is skipped and listed; the rollout carries on.</li>
            </ol>
          </div>

          <Problem error={start.error} />

          <div className="flex justify-end gap-2">
            <Button onClick={() => close(false)}>Cancel</Button>
            <Button variant="primary" disabled={!picked.length || start.isPending} onClick={() => start.mutate({ server_ids: picked.map((n) => n.id), batch })} title={picked.length ? undefined : "Tick at least one node"}>
              {start.isPending && <Loader2 className="size-4 animate-spin" />}
              Start rollout
            </Button>
          </div>
        </div>
      )}
    </Modal>
  );
}

/** A titled, read-only list of nodes in the rollout dialog. */
function NodeGroup({ title, count, children }: { title: string; count: number; children: ReactNode }) {
  return (
    <div className="rounded-md border border-line">
      <div className="flex items-center justify-between gap-2 border-b border-line bg-panel-2 px-3 py-1.5 text-xs text-muted">
        <span>{title}</span>
        <span className="font-mono text-2xs tabular-nums">{count}</span>
      </div>
      <ul className="max-h-40 divide-y divide-line overflow-y-auto">{children}</ul>
    </div>
  );
}

/** One line per rollout: status, batch progress, per-node results and the error that stopped it. */
export function RolloutProgress({ jobId, names, onDetails, onDismiss }: { jobId: string; names: Map<string, string>; onDetails: (id: string) => void; onDismiss?: () => void }) {
  const job = useJob(jobId);
  const j = job.data;
  const st = rec(j?.state);
  const total = num(st.batches);
  const done = j?.status === "succeeded" && total !== null ? total : (num(st.done_batches) ?? 0);
  const pct = total ? Math.min(100, Math.round((done / total) * 100)) : 0;
  const results = (Array.isArray(st.nodes) ? st.nodes : []).map(rec).filter((n) => typeof n.server_id === "string");
  const target = optStr(st.target) ?? optStr(rec(j?.payload).target);
  const auto = optStr(rec(j?.payload).origin) === "auto";

  return (
    <div className="space-y-1.5 border-b border-line px-4 py-2">
      <div className="flex min-w-0 flex-wrap items-center gap-x-3 gap-y-1 text-sm-dense">
        <span className="font-medium">Rollout{target ? <span className="font-mono text-2xs"> {target}</span> : null}</span>
        {auto && <Badge>automatic</Badge>}
        {j ? <Status value={j.status} /> : job.isError ? <span className="text-xs text-faint">—</span> : <Loader2 className="size-3.5 animate-spin text-muted" />}
        <span className="font-mono text-2xs text-muted tabular-nums">
          batch {total !== null ? `${Math.min(done + (isActive(j) ? 1 : 0), total)} of ${total}` : "—"}
        </span>
        <Meter
          value={pct}
          bar={j?.status === "failed" ? "bg-bad" : j?.status === "succeeded" ? "bg-ok" : "bg-accent"}
          className="h-1.5 w-32"
          role="progressbar"
          aria-valuemin={0}
          aria-valuemax={total ?? 0}
          aria-valuenow={done}
          aria-label="Batches done"
        />
        {j && (
          <span className="text-2xs text-faint" title={time(j.updated_at)}>
            {ago(j.updated_at)}
          </span>
        )}
        <span className="ml-auto flex gap-1">
          <Button variant="ghost" className="px-2 py-0.5 text-xs" onClick={() => onDetails(jobId)}>
            Details
          </Button>
          {onDismiss && !isActive(j) && (
            <Button variant="ghost" className="px-2 py-0.5 text-xs" onClick={onDismiss}>
              Dismiss
            </Button>
          )}
        </span>
      </div>
      {job.isError && !j && <Problem error={job.error} />}
      {j?.last_error && <Problem error={new Error(j.last_error)} />}
      {results.length > 0 && (
        <ul className="flex flex-wrap gap-1">
          {results.map((n, i) => {
            const id = str(n.server_id);
            const label = names.get(id) ?? short(id);
            const childJob = optStr(n.job_id);
            // A skipped node's job succeeded, but nothing was installed.
            const shown = str(n.outcome) === "skipped" ? "skipped" : str(n.status) || "unknown";
            const why = optStr(n.error) ?? optStr(n.reason);
            return (
              <li key={`${id}-${i}`} className="inline-flex max-w-full min-w-0 items-center gap-1 rounded border border-line px-1.5 py-0.5 text-xs" title={why ?? undefined}>
                <Link to="/nodes/$nodeId" params={{ nodeId: id }} className="min-w-0 truncate hover:text-accent">
                  {label}
                </Link>
                {childJob ? (
                  <button type="button" className="rounded focus-visible:outline" onClick={() => onDetails(childJob)} aria-label={`Job for ${label}`}>
                    <Status value={shown} />
                  </button>
                ) : (
                  <Status value={shown} />
                )}
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}
