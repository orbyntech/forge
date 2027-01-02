// Recent deployments on the Overview page: the last week in figures, then
// every deployment newest first, page by page.
import { Link } from "@tanstack/react-router";
import { Loader2, Rocket, Workflow } from "lucide-react";
import { useState } from "react";

import { useJobs, useProjects } from "../../api/hooks";
import type { Job } from "../../api/types";
import { type DeployBucket, DEPLOY_SOURCE_LABEL, type FeedDeployment, feedDeployActive, useDeploymentPages, useDeploymentStats } from "../../api/workloads";
import { MiniBars, type MiniPoint, dayLabel } from "../charts/Mini";
import { jobAction, useJobNames } from "../jobMeta";
import { PrincipalName } from "../PrincipalName";
import { Button, ErrorNote, Skeleton, ago, duration, time } from "../ui";
import { Card, Pill, StatusBadge } from "../ui/forge";
import { FeedDeploymentDrawer } from "./FeedDeploymentDrawer";

const DAY = 86_400_000;
const KIND: Record<string, string> = { rollback: "Rollback", auto_rollback: "Automatic rollback" };

const tone = (s: string) => (s === "succeeded" || s === "success" ? "ok" : s === "failed" || s === "aborted" ? "bad" : s === "rolled_back" ? "warn" : "");

/** The last 7 UTC days, today included: the days the server counts in. */
const weekStart = () => (Math.floor(Date.now() / DAY) - 6) * DAY;

/** Deploys, failures and rollbacks of the last week. Left out when the caller may not see the whole workspace. */
function Week() {
  const stats = useDeploymentStats({ since: weekStart(), bucket: "day" });
  const days: DeployBucket[] = Array.isArray(stats.data) ? stats.data : [];
  const sum = (k: "total" | "failed" | "rolled_back") => days.reduce((n, d) => n + d[k], 0);
  const [total, failed, back] = [sum("total"), sum("failed"), sum("rolled_back")];
  if (!total) return null;
  const bars: MiniPoint[] = days.map((d) => ({
    v: d.total,
    label: dayLabel(d.t),
    color: d.failed ? "bad" : d.rolled_back ? "warn" : "acc",
    note: [d.failed && `${d.failed} failed`, d.rolled_back && `${d.rolled_back} rolled back`].filter(Boolean).join(" · ") || undefined,
  }));
  const figures = [
    { label: "Deploys", value: total },
    { label: "Failed", value: failed, tone: failed ? "text-bad" : "" },
    { label: "Rolled back", value: back, tone: back ? "text-warn" : "" },
  ];
  return (
    <div className="mb-4 flex items-end gap-4 border-b border-line pb-3">
      {figures.map((f) => (
        <div key={f.label}>
          <div className={`text-lg font-semibold tabular-nums ${f.tone ?? ""}`}>{f.value}</div>
          <div className="text-2xs whitespace-nowrap text-muted">{f.label}</div>
        </div>
      ))}
      <div className="ml-auto w-28">
        <MiniBars points={bars} unit=" deploys" caption="Last 7 days" />
      </div>
    </div>
  );
}

/** One deployment: what, where, how it went, who started it and how long it took. */
function Row({ d, place, onOpen }: { d: FeedDeployment; place: string; onOpen: () => void }) {
  const live = feedDeployActive(d);
  const took = d.finished_at !== null ? duration(d.finished_at - d.created_at) : null;
  return (
    <div className={`ev2 ${tone(d.status)}`}>
      <div className="row" style={{ gap: 6, minWidth: 0 }}>
        <button type="button" className="linkbtn trunc" style={{ fontWeight: 600, fontSize: "inherit", textAlign: "left" }} onClick={onOpen} title={`Open the deploy of ${d.target_name}`}>
          {d.stack_id ? `stack ${d.target_name}` : d.target_name}
        </button>
        {d.release && <span className="mono xs faint">r{d.release}</span>}
        {d.kind && KIND[d.kind] && <Pill tone="warn">{KIND[d.kind]}</Pill>}
        <span className="grow" />
        {live && <Loader2 className="i animate-spin" aria-label="In progress" />}
        <StatusBadge status={d.status} />
      </div>
      {place && (
        <div className="xs faint trunc" title={place}>
          {place}
        </div>
      )}
      <div className="sm muted">
        <span title={time(d.created_at)}>{ago(d.created_at)}</span>
        {took && <span title={`Finished ${time(d.finished_at)}`}> · took {took}</span>}
        {" · "}
        {DEPLOY_SOURCE_LABEL[d.source]}
        {d.jobs.length > 1 && ` · ${d.jobs.length} jobs`}
        {d.principal && (
          <>
            {" · "}
            <PrincipalName value={d.principal} />
          </>
        )}
      </div>
    </div>
  );
}

/** On an older server without the feed: the newest jobs. */
function RecentJobs() {
  const jobs = useJobs();
  const names = useJobNames();
  const rows: Job[] = (Array.isArray(jobs.data) ? jobs.data : []).slice(0, 6);
  return (
    <>
      {rows.length === 0 ? (
        <div className="sm muted">Nothing has run yet.</div>
      ) : (
        <div className="timeline">
          {rows.map((j) => (
            <div key={j.id} className={`ev2 ${tone(j.status)}`}>
              <b className="trunc" style={{ display: "block" }} title={jobAction(j, names)}>
                {jobAction(j, names)}
              </b>
              <div className="sm muted">
                <span title={time(j.created_at)}>{ago(j.created_at)}</span> · {j.status}
              </div>
            </div>
          ))}
        </div>
      )}
      <div className="xs faint mt">
        <Workflow className="i" /> The deployments feed needs a newer server; showing jobs.
      </div>
    </>
  );
}

/** The deployments card of the Overview page. */
export function RecentDeployments() {
  const feed = useDeploymentPages();
  const projects = useProjects();
  const [open, setOpen] = useState<FeedDeployment>();
  // A refresh can move a row to the next page while both are shown.
  const rows = [...new Map((feed.data?.pages ?? []).flatMap((p) => p.rows).map((d) => [d.id, d])).values()];
  const places = new Map((Array.isArray(projects.data) ? projects.data : []).flatMap((p) => (Array.isArray(p.environments) ? p.environments : []).map((e) => [e.id, `${p.name} / ${e.name}`] as const)));
  const fallback = feed.isError && !feed.data;
  return (
    <Card title={fallback ? "Recent jobs" : "Recent deployments"} icon={<Rocket className="i" />} aside={<Link className="btn sm" to="/jobs">Jobs</Link>}>
      {fallback ? (
        <RecentJobs />
      ) : feed.isPending ? (
        <Skeleton rows={4} />
      ) : rows.length === 0 ? (
        <div className="sm muted">
          No deployments yet. <Link to="/services/new">Deploy a service</Link>
        </div>
      ) : (
        <>
          <Week />
          <div className="timeline">
            {rows.map((d) => (
              <Row key={d.id} d={d} place={places.get(d.environment_id) ?? ""} onOpen={() => setOpen(d)} />
            ))}
          </div>
          {feed.isFetchNextPageError && <ErrorNote error={feed.error} />}
          {feed.hasNextPage && (
            <Button className="w-full justify-center" onClick={() => void feed.fetchNextPage()} disabled={feed.isFetchingNextPage}>
              {feed.isFetchingNextPage && <Loader2 className="size-4 animate-spin" />}
              Load more
            </Button>
          )}
        </>
      )}
      {open && <FeedDeploymentDrawer row={rows.find((r) => r.id === open.id) ?? open} onClose={() => setOpen(undefined)} />}
    </Card>
  );
}
