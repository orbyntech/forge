import { Link } from "@tanstack/react-router";
import { Box, ExternalLink, FileText, Loader2, Play, RotateCw, ScrollText, Server as ServerIcon, Square, SquareTerminal } from "lucide-react";

import { useDeployment } from "../../api/deployments";
import { useContainerInspect, type ServiceAction } from "../../api/hooks";
import type { FeedDeployment } from "../../api/workloads";
import type { TreeService } from "../../lib/explorerTree";
import type { Pod } from "../../lib/pods";
import { RowMenu, type RowAction, ago, time, useRowMenu } from "../ui";
import { StatusBadge } from "../ui/forge";
import { PodCircle, PodLink } from "../workloads/Pods";

const TONE = { ok: "ok", ready: "ok", warn: "warn", bad: "bad", off: "" } as const;

/** What the page does for a pod's menu. */
interface PodActions {
  /** Start, stop or restart the copy that serves on the node. */
  onAction: (serverId: string, action: ServiceAction) => void;
  onLogs: (serverId: string) => void;
  /** Absent where the caller may not open a shell. */
  shellOf: (pod: Pod) => (() => void) | undefined;
  onOutput: (serverId: string) => void;
  onRollout: () => void;
  onOpen: (pod: Pod, tab?: "logs") => void;
  /** Why start, stop and restart are unavailable. */
  denied?: string;
}

/** An action the page sent and a node has not finished yet. */
interface Acting {
  serverId: string;
  action: string;
}

const DOING: Record<string, string> = { start: "starting", stop: "stopping", restart: "restarting" };

/** The pod while `acting` works on it: the node answers only once it is done, so its reported state would stay as it was. */
function during(pod: Pod, acting: Acting | undefined): Pod {
  const state = pod.serving && acting?.serverId === pod.serverId ? DOING[acting.action] : undefined;
  return state ? { ...pod, tone: "warn", busy: true, state, why: `The node is ${state} it` } : pod;
}

/**
 * Where a service runs: one box per node and a row per pod in it, with its
 * menu. While a rollout replaces a pod, the old and the new one are listed
 * together with their share of the traffic.
 */
export function ServicePods({ s, rollout, acting, ...on }: { s: TreeService; rollout?: FeedDeployment; acting?: Acting } & PodActions) {
  const rm = useRowMenu();
  return (
    <div className="col" style={{ gap: 12 }}>
      {rollout && <Rollout id={rollout.id} onOpen={on.onRollout} />}
      <div className="topo">
        {s.placements.map((p) => {
          const pods = s.pods.filter((x) => x.serverId === p.serverId).map((x) => during(x, acting));
          return (
            <div key={p.key} className="nodebox">
              <div className="row">
                <Link to="/nodes/$nodeId" params={{ nodeId: p.serverId }} className="trunc" title={`Open node ${p.nodeName}`}>
                  <b>{p.nodeName}</b>
                </Link>
                <span className="grow" />
                <span className="xs faint">{p.instance.role}</span>
              </div>
              {pods.map((pod) => {
                const actions = menuOf(s, pod, on);
                return (
                  <div key={pod.key} className="task pod-row" {...rm.rowProps(actions, `Actions for ${pod.name}`)}>
                    <PodCircle pod={pod} />
                    <div className="grow">
                      <PodLink pod={pod} runtime={s.runtime} serviceId={s.id} className="mono pod-name">
                        {pod.name}
                      </PodLink>
                      <div className="pod-meta">
                        {pod.release > 0 && <span>release {pod.release}</span>}
                        {pods.length > 1 && <span title="Share of this node's traffic">{pod.weight}% of traffic</span>}
                        {s.runtime === "container" && !pod.pending && <Since server={pod.serverId} container={pod.name} />}
                      </div>
                    </div>
                    <span title={pod.why}>
                      <StatusBadge status={pod.state} tone={TONE[pod.tone]} />
                    </span>
                    <RowMenu actions={actions} label={`Actions for ${pod.name} on ${pod.nodeName}`} />
                  </div>
                );
              })}
              {pods.length > 1 && (
                <div className="pod-split" role="img" aria-label={pods.map((x) => `${x.name} ${x.weight}%`).join(", ")}>
                  {pods.map((x) => (
                    <i key={x.key} className={x.release === Math.max(...pods.map((y) => y.release)) ? "new" : ""} style={{ flexGrow: x.weight }} />
                  ))}
                </div>
              )}
            </div>
          );
        })}
      </div>
      {rm.menu}
    </div>
  );
}

function menuOf(s: TreeService, pod: Pod, on: PodActions): RowAction[] {
  const container = s.runtime === "container";
  const shell = on.shellOf(pod);
  // Start, stop and restart go to the copy that serves; the other one belongs to its rollout.
  const why = pod.pending ? "Not deployed to this node yet" : !pod.serving ? "The rollout controls this copy" : (on.denied ?? (pod.busy ? `Wait: ${pod.state}` : undefined));
  const running = pod.tone === "ok" || pod.state === "degraded" || pod.state === "unhealthy";
  const stopped = pod.state === "stopped";
  const act = (action: ServiceAction) => () => on.onAction(pod.serverId, action);
  return [
    { label: container ? "Open container" : "Open on its node", icon: container ? Box : ServerIcon, tone: "accent", disabled: pod.pending, onSelect: () => on.onOpen(pod) },
    { label: "Logs", icon: ScrollText, tone: "accent", disabled: pod.pending, onSelect: () => (pod.serving || !container ? on.onLogs(pod.serverId) : on.onOpen(pod, "logs")) },
    { label: container ? "Shell" : "Node terminal", icon: SquareTerminal, tone: "accent", disabled: !shell || pod.pending, hint: shell ? undefined : "Needs shell access on this node", onSelect: () => shell?.() },
    { label: "Start", icon: Play, tone: "ok", disabled: !!why || running, hint: why ?? (running ? "Already running" : undefined), onSelect: act("start") },
    { label: "Stop", icon: Square, tone: "bad", disabled: !!why || stopped, hint: why ?? (stopped ? "Already stopped" : undefined), onSelect: act("stop") },
    { label: "Restart", icon: RotateCw, tone: "warn", disabled: !!why, hint: why, onSelect: act("restart") },
    { label: "Deployment output", icon: FileText, tone: "accent", hidden: !pod.serving, onSelect: () => on.onOutput(pod.serverId) },
    { label: "Open the rollout", icon: ExternalLink, tone: "accent", hidden: pod.serving, onSelect: on.onRollout },
  ];
}

const LABEL: Record<string, string> = { "blue-green": "Blue-green", canary: "Canary", rolling: "Rolling", recreate: "Recreate", manual: "Manual" };

/** The rollout under way: its strategy, the releases, and the step it is on. */
function Rollout({ id, onOpen }: { id: string; onOpen: () => void }) {
  const d = useDeployment(id).data;
  if (!d) return null;
  const total = d.steps.length;
  const at = Math.min(d.step, Math.max(0, total - 1));
  const waits = d.state === "awaiting_approval" ? "waiting for approval" : d.state === "paused" ? "paused" : undefined;
  return (
    <div className="pod-rollout">
      <div className="row wrap">
        {waits ? <StatusBadge status={d.state} label={waits} tone="warn" /> : <Loader2 className="i animate-spin" aria-label="In progress" />}
        <b>{LABEL[d.strategy] ?? d.strategy}</b>
        <span className="muted">{d.from_release ? `release ${d.from_release} → ${d.release_number}` : `release ${d.release_number}`}</span>
        <span className="grow" />
        <button type="button" className="linkbtn" onClick={onOpen}>
          Open rollout
        </button>
      </div>
      {total > 0 && (
        <>
          <div className="pod-steps" role="progressbar" aria-valuemin={0} aria-valuemax={total} aria-valuenow={d.step} aria-label="Rollout steps">
            {d.steps.map((x, i) => (
              <i key={i} className={i < d.step ? "done" : i === at ? "now" : ""} title={x} />
            ))}
          </div>
          <div className="xs muted">
            Step {at + 1} of {total}: {d.steps[at]}
          </div>
        </>
      )}
    </div>
  );
}

/** When the container started, or stopped. Nothing while the node has not answered: the badge already says how it is. */
function Since({ server, container }: { server: string; container: string }) {
  const c = useContainerInspect(server, container).data?.result;
  const at = c?.running ? c.started_at : c?.finished_at;
  if (!c || !at) return null;
  return (
    <span className="whitespace-nowrap" title={time(at)}>
      {c.running ? "started" : "stopped"} {ago(at)}
    </span>
  );
}
