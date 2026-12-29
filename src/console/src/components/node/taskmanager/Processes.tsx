// Task manager › Processes: one row per app (a Forge service, a container, a
// system service, Orbyn Forge) with its totals, opened to see its processes.
// Values refresh in place; the order stays still while the pointer is on the
// list (hold.ts), so a row does not move away from under a click.
import { Box, Container, Cpu, Gauge, Lock, Server as ServerIcon, ShieldCheck, Skull, X } from "lucide-react";
import { useState, type PointerEvent } from "react";

import { ApiError } from "../../../api/client";
import { cpuShare, type Proc, type ProcessSnapshot } from "../../../api/processes";
import type { Server } from "../../../api/types";
import { bytes } from "../../../lib/format";
import { Drawer, RowMenu, type RowAction } from "../../ui";
import { DataTable, type Column } from "../../ui/datatable";
import type { SortValue } from "../../ui/datatable-rows";
import { FEmpty, Hint, StatusBadge } from "../../ui/forge";
import { appRows, hold, rowValue, type Held } from "./hold";
import { owners, protectedWhy, type Owner, type OwnerIndex, type OwnerKind } from "./owner";
import { ProcessDetail } from "./ProcessDetail";
import { PriorityDialog, SIGNAL_LABEL, SignalDialog, type PendingSignal } from "./ProcessDialogs";
import { STATE_TONE, clock, pctText, stateOf } from "./state";

interface Row {
  p: Proc;
  owner: Owner;
  why?: string;
}

const OWNER_ICON = { forge: ShieldCheck, service: Box, container: Container, system: ServerIcon } as const;
const KIND_LABEL: Record<OwnerKind, string> = { service: "Services", container: "Containers", system: "System", forge: "Forge" };
const rowKey = (p: Proc) => `${p.pid}:${p.started}`;
const keyOf = (r: Row) => rowKey(r.p);
const appOf = (r: Row) => r.owner.key;
/** Oldest first: the order of rows with the same value, which the busiest-first answer of the node changes all the time. */
const byAge = (a: Proc, b: Proc) => a.started - b.started || a.pid - b.pid;
const sum = (rows: Row[], of: (p: Proc) => number) => rows.reduce((a, r) => a + of(r.p), 0);

/** The CPU cell: the part of the machine, and in the tooltip the part of a core. Coloured from one busy core. */
function CpuCell({ cpu, cores }: { cpu: number; cores: number }) {
  const share = cpuShare(cpu, cores);
  return (
    <span className={`mono ${share >= 50 ? "t-bad" : cpu >= 90 ? "t-warn" : ""}`} title={`${pctText(cpu)} of one core`}>
      {pctText(share)}
    </span>
  );
}

/** The process table with its actions and drawer. */
export function Processes({
  node,
  snapshot,
  filter,
  loading,
  error,
  index,
  canManage,
  onSearch,
  onChanged,
}: {
  node: Server;
  snapshot: ProcessSnapshot | undefined;
  /** The search the snapshot answers; `null` while the answer to a new one is on its way. */
  filter: string | null;
  loading: boolean;
  error: unknown;
  index: OwnerIndex;
  canManage: boolean;
  onSearch: (q: string) => void;
  onChanged: () => void;
}) {
  const [openPid, setOpenPid] = useState<number | null>(null);
  const [signal, setSignal] = useState<PendingSignal | null>(null);
  const [renice, setRenice] = useState<Proc | null>(null);
  // The list the order goes by while the pointer is on it.
  const [held, setHeld] = useState<Held<Row> | null>(null);
  const procs = [...(snapshot?.processes ?? [])].sort(byAge);
  const cores = snapshot?.summary.cpus.length ?? 1;
  const windows = snapshot?.summary.os === "windows";
  const caps = snapshot?.actions;
  const online = node.status === "online";
  const own = owners(procs, index, windows);
  const rows: Row[] = procs.map((p) => ({ p, owner: own.get(p.pid) ?? { key: `name:${p.name}`, label: p.name, kind: "system" }, why: protectedWhy(p, windows) }));
  const running = new Set(rows.map(keyOf));
  const holdNow = () => setHeld(hold(rows, keyOf, appOf, filter));
  if (held && filter !== null && held.filter !== filter) holdNow();
  const still = (of: (r: Row) => string | number) => rowValue(held, keyOf, of);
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
      sort: still((r) => r.p.name.toLowerCase()),
      cell: (r) => (
        <div style={{ minWidth: 0 }}>
          <span className="row" style={{ gap: 6 }}>
            <span className="nm tm-name trunc" title={r.p.name}>
              {r.p.name}
            </span>
            {r.why && <Lock className="i faint" aria-label="protected" />}
            {STATE_TONE[stateOf(r.p)] && <StatusBadge status={stateOf(r.p)} tone={STATE_TONE[stateOf(r.p)]} />}
          </span>
          <div className="xs faint trunc mono tm-cmdline" title={r.p.cmd}>
            {r.p.cmd}
          </div>
        </div>
      ),
    },
    { id: "pid", header: "PID", right: true, sort: still((r) => r.p.pid), cell: (r) => <span className="mono">{r.p.pid}</span> },
    { id: "cpu", header: "CPU", right: true, desc: true, sort: still((r) => r.p.cpu), cell: (r) => <CpuCell cpu={r.p.cpu} cores={cores} /> },
    { id: "mem", header: "Memory", right: true, desc: true, sort: still((r) => r.p.mem), cell: (r) => <span className="mono">{bytes(r.p.mem)}</span> },
    { id: "app", header: "App", flat: true, sort: still((r) => r.owner.label.toLowerCase()), cell: (r) => <span className="trunc">{r.owner.label}</span> },
    { id: "user", header: "User", sort: still((r) => r.p.user), cell: (r) => <span className="mono sm trunc" title={r.p.container && /^\d+$/.test(r.p.user) ? `User ${r.p.user} of the container` : r.p.user}>{r.p.user || "—"}</span> },
    { id: "state", header: "State", hidden: true, sort: still((r) => stateOf(r.p)), cell: (r) => <StatusBadge status={stateOf(r.p)} tone={STATE_TONE[stateOf(r.p)] ?? ""} /> },
    { id: "memp", header: "Mem %", right: true, desc: true, hidden: true, sort: still((r) => r.p.mem_pct), cell: (r) => <span className="mono">{pctText(r.p.mem_pct)}</span> },
    { id: "virt", header: "Virtual", right: true, desc: true, hidden: true, sort: still((r) => r.p.virt), cell: (r) => <span className="mono">{bytes(r.p.virt)}</span> },
    { id: "time", header: "CPU time", right: true, desc: true, hidden: true, sort: still((r) => r.p.cpu_time ?? 0), cell: (r) => <span className="mono">{clock(r.p.cpu_time)}</span> },
    ...(windows ? [] : [{ id: "nice", header: "Nice", right: true, hidden: true, sort: still((r: Row) => r.p.nice ?? 0), cell: (r: Row) => <span className="mono">{r.p.nice ?? "—"}</span> }]),
    {
      id: "act",
      header: "",
      label: "Actions",
      right: true,
      width: "92px",
      cell: (r) =>
        r.why ? (
          <span className="xs faint" title={r.why}>
            protected
          </span>
        ) : caps && canManage ? (
          <span className="row" style={{ gap: 2, justifyContent: "flex-end" }}>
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

  // What a group's header shows under the columns.
  const totals = (m: Row[]) => ({
    cpu: sum(m, (p) => p.cpu),
    mem: sum(m, (p) => p.mem),
    memp: sum(m, (p) => p.mem_pct),
    time: sum(m, (p) => p.cpu_time ?? 0),
  });
  const orderOf = (shown: Row[], column: string | null): SortValue => {
    const m = appRows(held, keyOf, appOf, shown, (k) => running.has(k));
    const first = m[0];
    if (!first) return null;
    switch (column) {
      case "cpu":
      case "mem":
      case "memp":
      case "time":
        return totals(m)[column];
      case "virt":
        return sum(m, (p) => p.virt);
      case "pid":
        return Math.min(...m.map((r) => r.p.pid));
      case "user":
        return first.p.user;
      default:
        return first.owner.label.toLowerCase();
    }
  };
  const s = snapshot?.summary;
  const other = s && s.cpu_processes !== null ? s.cpu_total - s.cpu_processes : 0;

  const open = openPid !== null ? rows.find((r) => r.p.pid === openPid) : undefined;
  const missing = error instanceof ApiError && (error.status === 404 || error.status === 405);

  return (
    <>
      <div onPointerEnter={(e: PointerEvent) => e.pointerType === "mouse" && holdNow()} onPointerLeave={() => setHeld(null)}>
        <DataTable
          rows={rows}
          rowKey={keyOf}
          columns={columns}
          noun="processes"
          placeholder="Search name, PID, user or command"
          text={(r) => `${r.p.name} ${r.p.pid} ${r.p.user} ${r.p.cmd} ${r.owner.label}`}
          onQueryChange={onSearch}
          quick={{ name: "Kind", values: ["service", "container", "system", "forge"], get: (r) => r.owner.kind, label: (v) => KIND_LABEL[v as OwnerKind] ?? v, tone: () => "" }}
          facets={[
            { label: "User", get: (r) => r.p.user || "—" },
            ...(windows ? [] : [{ label: "State", get: (r: Row) => stateOf(r.p) }]),
          ]}
          groupBy={[
            {
              label: "App",
              get: appOf,
              order: orderOf,
              render: (_k, m) => {
                const o = m[0]?.owner;
                const Icon = o ? OWNER_ICON[o.kind] : ServerIcon;
                return (
                  <>
                    <Icon className="i" />
                    <span className="trunc">{o?.label ?? "System"}</span>
                    {o?.service && <span className="xs faint trunc">{o.service.path}</span>}
                    {o?.kind === "container" && <span className="xs faint">container</span>}
                  </>
                );
              },
              cells: (_k, m) => {
                const t = totals(m);
                return {
                  cpu: <CpuCell cpu={t.cpu} cores={cores} />,
                  mem: <span className="mono">{bytes(t.mem)}</span>,
                  memp: <span className="mono">{pctText(t.memp)}</span>,
                  time: <span className="mono">{clock(m.every((r) => r.p.cpu_time === null) ? null : t.time)}</span>,
                };
              },
            },
          ]}
          startCollapsed
          onePage
          dense
          onRow={(r) => setOpenPid(r.p.pid)}
          loading={loading}
          error={missing ? undefined : error}
          storageKey="node-apps"
          sort="-cpu"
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
      </div>
      <p className="xs faint">
        CPU is the part of the whole machine, as in the figure above; point at a value for the part of one core. The order stays still while the pointer is on the list.
        {other >= 1 && s?.cpu_processes !== null && ` The listed processes use ${pctText(s?.cpu_processes ?? 0)} now; the other ${pctText(other)} went to the kernel and to programs that ran only for a moment.`}
        {snapshot && snapshot.matched > procs.length && ` The node sent the ${procs.length} busiest of ${snapshot.matched} processes; a search looks through all of them.`}
      </p>

      {openPid !== null && (
        <Drawer open onOpenChange={(o) => !o && setOpenPid(null)} title={open ? `${open.p.name} · ${open.p.pid}` : `Process ${openPid}`} sub={open ? open.owner.label : "ended"}>
          {open ? (
            <ProcessDetail
              proc={open.p}
              owner={open.owner}
              protectedBy={open.why}
              procs={procs}
              cores={cores}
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
            <Hint>This process has ended.</Hint>
          )}
        </Drawer>
      )}
      {signal && <SignalDialog key={`${signal.proc.pid}-${signal.signal}`} pending={signal} windows={windows} serverId={node.id} onClose={() => setSignal(null)} onDone={() => (setSignal(null), onChanged())} />}
      {renice && <PriorityDialog key={renice.pid} proc={renice} windows={windows} classes={caps?.priority_classes ?? []} serverId={node.id} onClose={() => setRenice(null)} onDone={() => (setRenice(null), onChanged())} />}
    </>
  );
}
