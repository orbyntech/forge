// The live view of one row of the deployments feed: a release rollout opens
// the rollout drawer; any other deploy (manual, webhook, stack, tag watch)
// shows what started it, as whom, and each of its jobs with live steps.
import { Link } from "@tanstack/react-router";
import { Loader2 } from "lucide-react";

import { useServers } from "../../api/hooks";
import { jobServer } from "../../api/stacks";
import { DEPLOY_SOURCE_LABEL, type FeedDeployment, runStatus, useDeployRunJobs } from "../../api/workloads";
import { NodeJobTabs } from "../JobLog";
import { jobAction, useJobNames } from "../jobMeta";
import { PrincipalName } from "../PrincipalName";
import { Drawer, Skeleton, Status, ago, time } from "../ui";
import { DeploymentDrawer } from "./DeploymentDrawer";
import { shortId } from "../../lib/shortId";

/** Opens the live view of `row`; `onClose` drops it. */
export function FeedDeploymentDrawer({ row, onClose }: { row: FeedDeployment; onClose: () => void }) {
  const servers = useServers();
  const nodes = Array.isArray(servers.data) ? servers.data : [];
  const hostOf = (id: string) => nodes.find((n) => n.id === id)?.hostname ?? (id ? shortId(id) : "—");
  if (row.source === "release") return <DeploymentDrawer id={row.id} hostOf={hostOf} onClose={onClose} />;
  return <RunDrawer row={row} hostOf={hostOf} onClose={onClose} />;
}

function Field({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <div className="min-w-0">
      <div className="text-2xs text-faint uppercase">{label}</div>
      <div className="truncate">{children}</div>
    </div>
  );
}

function RunDrawer({ row, hostOf, onClose }: { row: FeedDeployment; hostOf: (id: string) => string; onClose: () => void }) {
  const run = useDeployRunJobs(row.jobs);
  const names = useJobNames();
  const status = runStatus(run.jobs, row.status);
  const live = status === "running";
  const finished = live ? null : run.jobs.length ? Math.max(...run.jobs.map((j) => j.updated_at)) : row.finished_at;

  // A node with more than one job (a runtime install, then the deploy) names each job.
  const perNode = new Map<string, number>();
  for (const j of run.jobs) perNode.set(jobServer(j), (perNode.get(jobServer(j)) ?? 0) + 1);
  const tabs = run.jobs.map((j) => {
    const server = jobServer(j);
    const host = server ? hostOf(server) : jobAction(j, names);
    return { nodeId: j.id, nodeName: server && (perNode.get(server) ?? 0) > 1 ? `${host} · ${jobAction(j, names)}` : host, jobId: j.id };
  });

  return (
    <Drawer open wide onOpenChange={(o) => !o && onClose()} title={`Deploy of ${row.target_name}`} sub={`${DEPLOY_SOURCE_LABEL[row.source]} deploy`}>
      <div className="space-y-4 text-sm-dense">
        <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
          <Status value={status} />
          {live && <Loader2 className="size-3.5 animate-spin text-accent" aria-label="Live" />}
        </div>
        <div className="grid grid-cols-2 gap-x-4 gap-y-2 sm:grid-cols-3">
          <Field label="Trigger">{DEPLOY_SOURCE_LABEL[row.source]}</Field>
          <Field label="Target">
            {row.stack_id ? (
              <Link to="/stacks/$stackId" params={{ stackId: row.stack_id }}>
                stack {row.target_name}
              </Link>
            ) : row.service_id ? (
              <Link to="/services/$serviceId" params={{ serviceId: row.service_id }}>
                {row.target_name}
              </Link>
            ) : (
              row.target_name
            )}
          </Field>
          <Field label="As">
            <PrincipalName value={row.principal} />
          </Field>
          <Field label="Started">
            <span title={time(row.created_at)}>{ago(row.created_at)}</span>
          </Field>
          <Field label="Finished">{finished ? <span title={time(finished)}>{ago(finished)}</span> : live ? "running" : "—"}</Field>
          <Field label="Jobs">{row.jobs.length}</Field>
        </div>
        {run.failed.length > 0 && <p className="text-xs text-bad">{run.failed.length} job{run.failed.length === 1 ? "" : "s"} could not be loaded (pruned, or not yours to see).</p>}
        {run.pending && !run.jobs.length ? <Skeleton rows={4} /> : <NodeJobTabs jobs={tabs} />}
      </div>
    </Drawer>
  );
}
