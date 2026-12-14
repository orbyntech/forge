// Task manager › Processes: the snapshot as a DataTable nested by owner
// (Forge & system, one group per Forge service, System), with a state quick
// filter, User and Owner facets, row actions and a process drawer. Values
// refresh in place, so search, filters, sort and paging keep their state.
import { Link } from "@tanstack/react-router";
import { Box, Container, Cpu, Gauge, Lock, Pause, Server as ServerIcon, Skull, X } from "lucide-react";
import { useState } from "react";

import { ApiError } from "../../../api/client";
import type { Proc, ProcessSnapshot } from "../../../api/processes";
import type { Server } from "../../../api/types";
import { bytes, duration } from "../../../lib/format";
import { CopyButton, Drawer, RowMenu, type RowAction } from "../../ui";
import { DataTable, type Column } from "../../ui/datatable";
import { FEmpty, Hint, Pill, StatusBadge, type FTone } from "../../ui/forge";
import { owners, protectedWhy, type Owner, type OwnerIndex } from "./owner";
import { PriorityDialog, SIGNAL_LABEL, SignalDialog, type PendingSignal } from "./ProcessDialogs";

const LINUX_STATE: Record<string, string> = { R: "running", S: "sleeping", D: "disk wait", T: "stopped", t: "traced", Z: "zombie", I: "idle", X: "dead", W: "paging", P: "parked" };
const STATE_TONE: Record<string, FTone> = { running: "ok", sleeping: "", idle: "", "disk wait": "warn", stopped: "warn", traced: "warn", zombie: "bad", dead: "bad" };

/** The state word of a process: htop's letter spelled out; Windows reports none. */
const stateOf = (p: Proc) => (p.state ? (LINUX_STATE[p.state] ?? p.state) : "running");
const clock = (secs: number) => (secs > 0 ? duration(secs * 1000) : "—");
const startedAgo = (p: Proc) => (p.started > 0 ? new Date(p.started * 1000).toLocaleString() : "—");

interface Row {
  p: Proc;
  owner: Owner;
  /** The parent is in the same group: indent under it. */
  child: boolean;
  why?: string;
}

const OWNER_ICON = { protected: Lock, service: Box, container: Container, system: ServerIcon } as const;

/** The process table with its actions and drawer. */
export function Processes({
  node,
  snapshot,
  loading,
  error,
  index,
  canManage,
  onChanged,
}: {
  node: Server;
  snapshot: ProcessSnapshot | undefined;
  loading: boolean;
  error: unknown;
  index: OwnerIndex;
  canManage: boolean;
  onChanged: () => void;
}) {
  const [openPid, setOpenPid] = useState<number | null>(null);
  const [signal, setSignal] = useState<PendingSignal | null>(null);
  const [renice, setRenice] = useState<Proc | null>(null);
  const procs = snapshot?.processes ?? [];
  const windows = snapshot?.summary.os === "windows";
  const caps = snapshot?.actions;
  const online = node.status === "online";
  const own = owners(procs, index, windows);
  const rows: Row[] = procs.map((p) => {
    const owner = own.get(p.pid) ?? { key: "9:system", label: "System", kind: "system" as const };
    const parent = p.ppid !== null ? own.get(p.ppid) : undefined;
    return { p, owner, child: !!parent && parent.key === owner.key && procs.some((x) => x.pid === p.ppid), why: protectedWhy(p, windows) };
  });
  const may = canManage && !!caps && online;
  const noManage = !online ? `The node is ${node.status}` : !canManage ? "Needs process.manage on this node" : !caps ? "This agent does not offer process actions" : undefined;

  const endLabel = windows ? "End task" : "End process (SIGTERM)";
  const actions = (p: Proc, why: string | undefined): RowAction[] => {
    if (!caps) return [];
    const off = why ?? noManage;
    const list: RowAction[] = [];
    if (windows) {
      if (caps.signals.includes("term")) list.push({ label: "End task", icon: X, disabled: !!off, hint: off, onSelect: () => setSignal({ proc: p, signal: "term", tree: false }) });
      if (caps.signals.includes("kill")) {
        list.push({ label: "End process", icon: Skull, danger: true, disabled: !!off, hint: off, onSelect: () => setSignal({ proc: p, signal: "kill", tree: false }) });
        if (caps.tree) list.push({ label: "End process tree", icon: Skull, danger: true, disabled: !!off, hint: off, onSelect: () => setSignal({ proc: p, signal: "kill", tree: true }) });
      }
      if (caps.priority_classes.length) list.push({ label: "Priority class…", icon: Gauge, disabled: !!off, hint: off, onSelect: () => setRenice(p) });
    } else {
      if (caps.nice) list.push({ label: "Renice…", icon: Gauge, disabled: !!off, hint: off, onSelect: () => setRenice(p) });
      for (const sig of caps.signals) list.push({ label: SIGNAL_LABEL[sig] ?? sig, icon: sig === "kill" ? Skull : X, danger: sig === "kill" || sig === "term", disabled: !!off, hint: off, onSelect: () => setSignal({ proc: p, signal: sig, tree: false }) });
      if (caps.tree && caps.signals.includes("term")) list.push({ label: "End process tree", icon: Skull, danger: true, disabled: !!off, hint: off, onSelect: () => setSignal({ proc: p, signal: "term", tree: true }) });
    }
    return list;
  };

  const columns: Column<Row>[] = [
    {
      id: "name",
      header: "Name",
      sort: (r) => r.p.name.toLowerCase(),
      cell: (r) => (
        <div style={{ minWidth: 0, paddingLeft: r.child ? 14 : 0 }}>
          <span className="row" style={{ gap: 4 }}>
            {r.child && <span className="faint" aria-hidden>└</span>}
            <span className="nm tm-name trunc" title={r.p.name}>
              {r.p.name}
            </span>
            {r.why && <Lock className="i faint" aria-label="protected" />}
          </span>
          <div className="xs faint trunc mono tm-cmdline" title={r.p.cmd}>
            {r.p.cmd}
          </div>
        </div>
      ),
    },
    { id: "pid", header: "PID", right: true, sort: (r) => r.p.pid, cell: (r) => <span className="mono">{r.p.pid}</span> },
    { id: "cpu", header: "CPU", right: true, sort: (r) => r.p.cpu, cell: (r) => <span className={`mono ${r.p.cpu >= 50 ? "t-bad" : r.p.cpu >= 10 ? "t-warn" : ""}`}>{r.p.cpu.toFixed(1)}%</span> },
    { id: "mem", header: "Memory", right: true, sort: (r) => r.p.mem, cell: (r) => <span className="mono">{bytes(r.p.mem)}</span> },
    { id: "user", header: "User", sort: (r) => r.p.user, cell: (r) => <span className="mono sm trunc" title={r.p.user}>{r.p.user || "—"}</span> },
    { id: "state", header: "State", sort: (r) => stateOf(r.p), cell: (r) => <StatusBadge status={stateOf(r.p)} tone={STATE_TONE[stateOf(r.p)] ?? ""} /> },
    { id: "memp", header: "Mem %", right: true, hidden: true, sort: (r) => r.p.mem_pct, cell: (r) => <span className="mono">{r.p.mem_pct.toFixed(1)}%</span> },
    { id: "virt", header: "Virtual", right: true, hidden: true, sort: (r) => r.p.virt, cell: (r) => <span className="mono">{bytes(r.p.virt)}</span> },
    { id: "time", header: "CPU time", right: true, hidden: true, sort: (r) => r.p.time, cell: (r) => <span className="mono">{clock(r.p.time)}</span> },
    ...(windows ? [] : [{ id: "nice", header: "Nice", right: true, hidden: true, sort: (r: Row) => r.p.nice ?? 0, cell: (r: Row) => <span className="mono">{r.p.nice ?? "—"}</span> }]),
    {
      id: "act",
      header: "",
      label: "Actions",
      right: true,
      width: "112px",
      cell: (r) =>
        r.why ? (
          <span className="xs faint" title={r.why}>
            protected
          </span>
        ) : caps && canManage ? (
          <span className="row" style={{ gap: 2, justifyContent: "flex-end" }}>
            <button type="button" className="btn sm ghost" disabled title="Suspend and resume are not offered by the agent yet" aria-label={`Suspend ${r.p.name}`}>
              <Pause className="i" />
            </button>
            {caps.signals.includes("term") && (
              <button type="button" className="btn sm ghost" disabled={!may} title={noManage ?? endLabel} aria-label={`${endLabel}: ${r.p.name} (${r.p.pid})`} onClick={() => setSignal({ proc: r.p, signal: "term", tree: false })}>
                <X className="i" />
              </button>
            )}
            <RowMenu actions={actions(r.p, r.why)} label={`Actions for ${r.p.name} (${r.p.pid})`} />
          </span>
        ) : null,
    },
  ];

  const open = openPid !== null ? rows.find((r) => r.p.pid === openPid) : undefined;
  const missing = error instanceof ApiError && (error.status === 404 || error.status === 405);

  return (
    <>
      <DataTable
        rows={rows}
        rowKey={(r) => `${r.p.pid}:${r.p.started}`}
        columns={columns}
        noun="processes"
        placeholder="Search name, PID, user or command"
        text={(r) => `${r.p.name} ${r.p.pid} ${r.p.user} ${r.p.cmd}`}
        quick={{ get: (r) => stateOf(r.p), tone: (v) => STATE_TONE[v] ?? "" }}
        facets={[
          { label: "User", get: (r) => r.p.user || "—" },
          { label: "Owner", get: (r) => r.owner.label },
        ]}
        groupBy={[
          {
            label: "Owner",
            get: (r) => r.owner.key,
            render: (_k, m) => {
              const o = m[0]?.owner;
              const Icon = o ? OWNER_ICON[o.kind] : ServerIcon;
              return (
                <>
                  <Icon className="i" />
                  <span>{o?.label ?? "System"}</span>
                  {o?.service && <span className="xs faint">{o.service.path}</span>}
                  {o?.kind === "container" && <span className="xs faint">container</span>}
                </>
              );
            },
            aside: (_k, m) => (
              <Pill tone="line">
                {m.reduce((a, r) => a + r.p.cpu, 0).toFixed(1)}% · {bytes(m.reduce((a, r) => a + r.p.mem, 0))}
              </Pill>
            ),
          },
        ]}
        onRow={(r) => setOpenPid(r.p.pid)}
        loading={loading}
        error={missing ? undefined : error}
        storageKey="node-processes"
        sort="-cpu"
        pageSize={25}
        empty={
          missing ? (
            <FEmpty icon={<Cpu className="i" />} title="This server can't list processes">
              It is older than the task manager. Update Orbyn Forge to see the node's processes.
            </FEmpty>
          ) : (
            <FEmpty icon={<Cpu className="i" />} title={online ? "No processes reported yet" : "No snapshot"}>
              {online ? "The agent answers within a few seconds." : "Processes are read live while the node is online."}
            </FEmpty>
          )
        }
      />
      {snapshot && snapshot.matched > procs.length && <p className="xs faint">The agent sent the {procs.length} busiest of {snapshot.matched} processes.</p>}

      {openPid !== null && (
        <Drawer open onOpenChange={(o) => !o && setOpenPid(null)} title={open ? `${open.p.name} · ${open.p.pid}` : `Process ${openPid}`} sub={open ? open.owner.label : "ended"}>
          {open ? (
            <ProcessDetail
              row={open}
              procs={procs}
              windows={windows}
              node={node}
              tree={caps?.tree === true}
              onSignal={(sig, tree) => setSignal({ proc: open.p, signal: sig, tree })}
              onRenice={() => setRenice(open.p)}
              signals={caps?.signals ?? []}
              may={may && !open.why}
              why={open.why ?? noManage}
            />
          ) : (
            <Hint>This process is no longer in the snapshot: it ended, or it is no longer among the busiest the agent sends.</Hint>
          )}
        </Drawer>
      )}
      {signal && <SignalDialog key={`${signal.proc.pid}-${signal.signal}`} pending={signal} windows={windows} serverId={node.id} onClose={() => setSignal(null)} onDone={() => (setSignal(null), onChanged())} />}
      {renice && <PriorityDialog key={renice.pid} proc={renice} windows={windows} classes={caps?.priority_classes ?? []} serverId={node.id} onClose={() => setRenice(null)} onDone={() => (setRenice(null), onChanged())} />}
    </>
  );
}

/** The drawer body: facts, resources, children, priority and signals. */
function ProcessDetail({
  row,
  procs,
  windows,
  node,
  signals,
  tree,
  may,
  why,
  onSignal,
  onRenice,
}: {
  row: Row;
  procs: Proc[];
  windows: boolean;
  node: Server;
  tree: boolean;
  signals: string[];
  may: boolean;
  why?: string;
  onSignal: (signal: string, tree: boolean) => void;
  onRenice: () => void;
}) {
  const { p, owner } = row;
  const parent = p.ppid !== null ? procs.find((x) => x.pid === p.ppid) : undefined;
  const kids = procs.filter((x) => x.ppid === p.pid);
  return (
    <div className="col" style={{ gap: 0 }}>
      {row.why ? (
        <Hint tone="warn" icon={<Lock className="i" />}>
          <b>{p.name}</b> is protected: {row.why}. The agent refuses to signal it.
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
          <dd>{startedAgo(p)}</dd>
          <dt>Owner</dt>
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
          <dd className="mono">{p.cpu.toFixed(1)}%</dd>
          <dt>Memory (RSS)</dt>
          <dd>
            <span className="mono">{bytes(p.mem)}</span> <span className="xs faint">· {p.mem_pct.toFixed(1)}% · virtual {bytes(p.virt)}</span>
          </dd>
          <dt>CPU time</dt>
          <dd className="mono">{clock(p.time)}</dd>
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
              <span className="mono xs">{k.cpu.toFixed(1)}%</span>
              <span className="mono xs">{bytes(k.mem)}</span>
            </div>
          ))
        ) : (
          <span className="sm faint">None in the snapshot.</span>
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

      <p className="xs faint mt">Not reported by the agent yet: threads, cgroup, disk I/O, open files, sockets, environment, CPU affinity, I/O class, suspend/resume and dumps.</p>
    </div>
  );
}
