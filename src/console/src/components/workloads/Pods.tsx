// A service's pods as circles: green runs, orange (turning) starts, a green
// ring is ready but has no traffic yet, red failed, grey is stopped or draining.
import { Link } from "@tanstack/react-router";
import { ChevronRight } from "lucide-react";
import type { ReactNode } from "react";

import type { Pod } from "../../lib/pods";
import type { TreeService } from "../../lib/explorerTree";
import { Tip } from "../ui";
import { StatusBadge, toneOf } from "../ui/forge";
import { replicasOf, svcStatus } from "./status";

/** Circles shown before "+n". */
const SHOWN = 12;

/** A pod's circle on its own (decorative: its label sits next to it). */
export const PodCircle = ({ pod }: { pod: Pick<Pod, "tone" | "busy"> }) => <i aria-hidden className={`pod-c pod-${pod.tone}${pod.busy ? " busy" : ""}`} />;

/** Opens the pod: its container, or its node's services for a Linux daemon. */
export function PodLink({ pod, runtime, serviceId, className, children }: { pod: Pod; runtime: string; serviceId: string; className?: string; children: ReactNode }) {
  const label = `${pod.name} on ${pod.nodeName}: ${pod.state}`;
  if (pod.pending)
    return (
      <span className={className} tabIndex={0} role="img" aria-label={label}>
        {children}
      </span>
    );
  if (runtime === "container")
    return (
      <Link to="/nodes/$nodeId/containers/$containerId" params={{ nodeId: pod.serverId, containerId: pod.name }} className={className} aria-label={label}>
        {children}
      </Link>
    );
  if (runtime === "systemd")
    return (
      <Link to="/nodes/$nodeId" params={{ nodeId: pod.serverId }} search={{ tab: "services" }} className={className} aria-label={label}>
        {children}
      </Link>
    );
  return (
    <Link to="/services/$serviceId" params={{ serviceId }} className={className} aria-label={label}>
      {children}
    </Link>
  );
}

function PodCard({ pod, error }: { pod: Pod; error?: string | null }) {
  return (
    <div className="pod-card">
      <div className="row">
        <PodCircle pod={pod} />
        <b>{pod.state}</b>
        {pod.role === "standby" && <span className="text-faint">standby</span>}
      </div>
      <p className="text-muted">{pod.why}</p>
      <dl>
        <dt>Node</dt>
        <dd>{pod.nodeName}</dd>
        <dt>Name</dt>
        <dd className="font-mono break-all">{pod.name}</dd>
        {pod.release > 0 && (
          <>
            <dt>Release</dt>
            <dd>#{pod.release}</dd>
          </>
        )}
        {pod.slot && (
          <>
            <dt>Slot</dt>
            <dd>{pod.slot}</dd>
          </>
        )}
        {!pod.pending && (
          <>
            <dt>Traffic</dt>
            <dd>{pod.role === "standby" ? "only when every replica is down" : `${pod.weight}%`}</dd>
          </>
        )}
      </dl>
      {error && <p className="break-words text-bad">{error}</p>}
      {!pod.pending && <p className="text-faint">Click to open it.</p>}
    </div>
  );
}

/** One circle per pod; the copies on one node sit together, the old release before the new one. */
function PodCircles({ s }: { s: TreeService }) {
  const shown = s.pods.slice(0, SHOWN);
  const errorOf = (p: Pod) => (p.tone === "bad" && p.serving ? s.placements.find((x) => x.serverId === p.serverId)?.instance.last_error : undefined);
  return (
    <span className="pods">
      {shown.map((p, i) => (
        <span key={p.key} className="pod-wrap">
          {i > 0 && shown[i - 1]?.serverId === p.serverId && <ChevronRight className="i pod-to" aria-label="is replaced by" />}
          <Tip content={<PodCard pod={p} error={errorOf(p)} />}>
            <span>
              <PodLink pod={p} runtime={s.runtime} serviceId={s.id} className="pod">
                <PodCircle pod={p} />
              </PodLink>
            </span>
          </Tip>
        </span>
      ))}
      {s.pods.length > SHOWN && <em>+{s.pods.length - SHOWN}</em>}
    </span>
  );
}

/** The circles without links or cards, for a place that is a link itself. */
export function PodDots({ s }: { s: TreeService }) {
  return (
    <span className="pods pod-dots">
      {s.pods.slice(0, SHOWN).map((p) => (
        <span key={p.key} title={`${p.nodeName}: ${p.state}`}>
          <PodCircle pod={p} />
        </span>
      ))}
      {s.pods.length > SHOWN && <em>+{s.pods.length - SHOWN}</em>}
    </span>
  );
}

/** Status and replicas in one cell: the pods, how many of the wanted ones run, and the service's status word. */
export function PodsCell({ s }: { s: TreeService }) {
  const status = svcStatus(s);
  const [run, want] = replicasOf(s);
  // Docker Swarm places the tasks, and a service without nodes has none: no circles to show.
  if (!s.pods.length)
    return (
      <span className="row" style={{ gap: 8 }}>
        <StatusBadge status={status} />
        {s.swarm && <span className="faint sm">× {want}</span>}
      </span>
    );
  const next = s.pods.find((p) => !p.serving && p.busy && p.tone !== "off");
  return (
    <span className="pods-cell">
      <PodCircles s={s} />
      <span className={`sm t-${toneOf(status) || "mute"}`}>
        <b className="mono">
          {run}/{want}
        </b>{" "}
        {status}
        {next && next.release > 0 && <span className="faint"> · #{next.release} {next.state}</span>}
      </span>
    </span>
  );
}
