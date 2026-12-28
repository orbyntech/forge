// The task manager's drawer: everything the agent reports about one process,
// its children, and what can be done to it.
import { Link } from "@tanstack/react-router";
import { Gauge, Lock, Skull, X } from "lucide-react";

import { cpuShare, type Proc } from "../../../api/processes";
import type { Server } from "../../../api/types";
import { bytes } from "../../../lib/format";
import { CopyButton } from "../../ui";
import { Hint, StatusBadge } from "../../ui/forge";
import type { Owner } from "./owner";
import { STATE_TONE, clock, pctText, stateOf } from "./state";

const startedAt = (p: Proc) => (p.started > 0 ? new Date(p.started * 1000).toLocaleString() : "—");

/** The drawer body: facts, resources, children, priority and signals. */
export function ProcessDetail({
  proc: p,
  owner,
  protectedBy,
  procs,
  cores,
  windows,
  node,
  signals,
  tree,
  may,
  why,
  onSignal,
  onRenice,
}: {
  proc: Proc;
  owner: Owner;
  /** Why the agent refuses to act on it, if it does. */
  protectedBy?: string;
  procs: Proc[];
  cores: number;
  windows: boolean;
  node: Server;
  tree: boolean;
  signals: string[];
  may: boolean;
  why?: string;
  onSignal: (signal: string, tree: boolean) => void;
  onRenice: () => void;
}) {
  const parent = p.ppid !== null ? procs.find((x) => x.pid === p.ppid) : undefined;
  const kids = procs.filter((x) => x.ppid === p.pid);
  return (
    <div className="col" style={{ gap: 0 }}>
      {protectedBy ? (
        <Hint tone="warn" icon={<Lock className="i" />}>
          <b>{p.name}</b> is protected: {protectedBy}. The agent refuses to signal it.
        </Hint>
      ) : owner.service ? (
        <Hint>
          Run by{" "}
          <Link to="/services/$serviceId" params={{ serviceId: owner.service.id }}>
            {owner.service.name}
          </Link>
          . Forge restarts it according to the service's restart policy; to stop it for good, stop or scale the service.
        </Hint>
      ) : null}

      <div className="tm-sec">
        <h4>Process</h4>
        <dl className="dl">
          <dt>PID</dt>
          <dd className="mono">{p.pid}</dd>
          <dt>Parent</dt>
          <dd>{parent ? <span><span className="mono">{parent.pid}</span> {parent.name}</span> : <span className="mono">{p.ppid ?? "—"}</span>}</dd>
          <dt>User</dt>
          <dd className="mono">{p.user || "—"}</dd>
          <dt>State</dt>
          <dd>
            <StatusBadge status={stateOf(p)} tone={STATE_TONE[stateOf(p)] ?? ""} />
          </dd>
          <dt>Started</dt>
          <dd>{startedAt(p)}</dd>
          <dt>App</dt>
          <dd>
            {owner.service ? (
              <Link to="/services/$serviceId" params={{ serviceId: owner.service.id }}>
                {owner.service.name} <span className="faint xs">{owner.service.path}</span>
              </Link>
            ) : owner.container ? (
              <Link to="/nodes/$nodeId/containers/$containerId" params={{ nodeId: node.id, containerId: owner.container }}>
                {owner.container}
              </Link>
            ) : (
              owner.label
            )}
          </dd>
          <dt>Command</dt>
          <dd>
            <code className="mono xs tm-cmd">{p.cmd}</code>
            <div className="mt-1">
              <CopyButton text={p.cmd} />
            </div>
          </dd>
        </dl>
      </div>

      <div className="tm-sec">
        <h4>Resources</h4>
        <dl className="dl">
          <dt>CPU</dt>
          <dd>
            <span className="mono">{pctText(cpuShare(p.cpu, cores))}</span> <span className="xs faint">of the machine · {pctText(p.cpu)} of one core</span>
          </dd>
          <dt>Memory (RSS)</dt>
          <dd>
            <span className="mono">{bytes(p.mem)}</span> <span className="xs faint">· {p.mem_pct.toFixed(1)}% · virtual {bytes(p.virt)}</span>
          </dd>
          <dt>CPU time</dt>
          <dd>
            <span className="mono">{clock(p.cpu_time)}</span> <span className="xs faint">in the {clock(p.time)} since it started</span>
          </dd>
          {!windows && (
            <>
              <dt>Nice</dt>
              <dd className="mono">{p.nice ?? "—"}</dd>
            </>
          )}
        </dl>
      </div>

      <div className="tm-sec">
        <h4>Child processes</h4>
        {kids.length ? (
          kids.map((k) => (
            <div key={k.pid} className="row tm-kid">
              <span className="mono faint">{k.pid}</span>
              <span className="grow trunc" title={k.cmd}>
                {k.name}
              </span>
              <span className="mono xs">{pctText(cpuShare(k.cpu, cores))}</span>
              <span className="mono xs">{bytes(k.mem)}</span>
            </div>
          ))
        ) : (
          <span className="sm faint">None.</span>
        )}
      </div>

      <div className="tm-sec">
        <h4>{windows ? "Priority class" : "Priority"}</h4>
        <button type="button" className="btn sm" disabled={!may} title={why} onClick={onRenice}>
          <Gauge className="i" />
          {windows ? "Change priority class…" : `Renice (now ${p.nice ?? 0})…`}
        </button>
      </div>

      {!windows && signals.length > 0 && (
        <div className="tm-sec">
          <h4>Send a signal</h4>
          <div className="row wrap" style={{ gap: 6 }}>
            {signals.map((s) => (
              <button key={s} type="button" className={`btn sm ${s === "kill" ? "danger" : ""}`} disabled={!may} title={why} onClick={() => onSignal(s, false)}>
                SIG{s.toUpperCase()}
              </button>
            ))}
          </div>
        </div>
      )}

      <div className="tm-sec">
        <h4>End</h4>
        <div className="row wrap" style={{ gap: 6 }}>
          {signals.includes("term") && (
            <button type="button" className="btn sm danger" disabled={!may} title={why} onClick={() => onSignal("term", false)}>
              <X className="i" />
              {windows ? "End task" : "End process"}
            </button>
          )}
          {tree && kids.length > 0 && signals.includes(windows ? "kill" : "term") && (
            <button type="button" className="btn sm danger" disabled={!may} title={why} onClick={() => onSignal(windows ? "kill" : "term", true)}>
              <Skull className="i" />
              End tree ({kids.length + 1})
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
