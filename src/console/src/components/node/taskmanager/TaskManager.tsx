// Node › Task manager (design/plans/mockups/node.md, "Task manager tab"): a
// live bar with the refresh interval, a summary strip with sparklines, and the
// Processes, Performance, Ports, Sessions and Startup views.
//
// What the agent reports today (`GET /servers/{id}/processes`, `/metrics`):
// per-core CPU, load, memory and swap, task counts, uptime, and up to 150
// processes (PID, parent, user, state, CPU, RSS, virtual memory, nice, CPU
// time, start time, command), plus SIGTERM/SIGKILL (and SIGHUP/SIGINT on
// Linux), process trees and nice/priority class. Not reported, so not shown:
// thread counts, disk I/O rates, suspend/resume, cgroups, open files and
// sockets, environment variables, affinity, dumps, listening ports, sessions,
// startup items and pressure stall information.
import { Activity, Cpu, Gauge, LogIn, Network, Power } from "lucide-react";
import { type ReactNode, useEffect, useMemo, useState } from "react";

import { useWorkloads } from "../../../api/explorer";
import { useNodeContainers, useNodeMetrics, type MetricSample } from "../../../api/hooks";
import { useProcesses } from "../../../api/processes";
import type { Server } from "../../../api/types";
import { readPref, writePref } from "../../../app/prefs";
import { bytes, bytesRate, uptime } from "../../../lib/format";
import { MiniArea, type MiniPoint } from "../../charts/Mini";
import { fmtPct } from "../../charts/TimeSeries";
import { containerNameOf } from "../../service-editor/sections";
import { isStackService } from "../../stacks/StackBadge";
import { Select } from "../../ui";
import { FEmpty, Hint, Pill, TabBar, type TabDef } from "../../ui/forge";
import { nsSlug } from "../../../lib/nsSlug";
import type { OwnerIndex, OwnerService } from "./owner";
import { Performance } from "./Performance";
import { Processes } from "./Processes";

const INTERVALS = [
  { label: "1 s", ms: 1000 },
  { label: "2 s", ms: 2000 },
  { label: "5 s", ms: 5000 },
  { label: "Paused", ms: 0 },
];
const PREF = "forge-proc-interval";
const KEEP = 60 * 60_000;

type Sub = "processes" | "performance" | "ports" | "sessions" | "startup";

const hhmmss = (t: number) => new Date(t).toLocaleTimeString();
const pct = (a: number, b: number) => (b > 0 ? (a / b) * 100 : 0);

/** True while the browser tab is visible; polling stops when it is hidden. */
function useVisible() {
  const [visible, setVisible] = useState(() => typeof document === "undefined" || document.visibilityState === "visible");
  useEffect(() => {
    const on = () => setVisible(document.visibilityState === "visible");
    document.addEventListener("visibilitychange", on);
    return () => document.removeEventListener("visibilitychange", on);
  }, []);
  return visible;
}

/** Which Forge service a container name or a native app's Linux user belongs to, for the process groups. */
function useOwnerIndex(node: Server): OwnerIndex {
  const w = useWorkloads();
  const containers = useNodeContainers([node.id]).get(node.id);
  return useMemo(() => {
    const list = Array.isArray(containers) ? containers : [];
    const byContainer = new Map<string, OwnerService>();
    const byUser = new Map<string, OwnerService>();
    for (const r of w.rows) {
      if (!r.s.placements.some((p) => p.serverId === node.id)) continue;
      const spec = r.s.service.spec;
      const ns = spec?.environment ?? r.env.name;
      const svc = { id: r.s.id, name: r.s.name, path: `${r.project.name} / ${r.env.name}` };
      if (r.s.runtime === "systemd") byUser.set(`${ns}-${r.s.name}`, svc);
      else if (isStackService(r.s.service)) {
        const project = spec?.stack ? `forge-${nsSlug(r.env.name)}-${spec.stack}` : undefined;
        for (const c of list) if (project && c.labels?.["com.docker.compose.project"] === project && c.labels?.["com.docker.compose.service"] === spec?.service) byContainer.set(c.name, svc);
      } else byContainer.set(containerNameOf(r.s.service, r.env.name), svc);
    }
    return { containers: list.map((c) => ({ id: c.id, name: c.name })), byContainer, byUser };
  }, [w.rows, containers, node.id]);
}

/** One cell of the summary strip: label, value, sparkline and a sub line. */
function Cell({ label, value, points, unit, color, sub, max }: { label: string; value: string; points: MiniPoint[]; unit: string; color: "acc" | "acc2" | "vio" | "ok"; sub: string; max?: number }) {
  return (
    <div className="tm-cell">
      <div className="row">
        <b className="xs muted grow">{label}</b>
        <span className="mono sm">{value}</span>
      </div>
      {points.length > 1 ? <MiniArea points={points} unit={unit} color={color} caption={`${label} · last ${points.length} samples`} max={max} /> : <div className="xs faint" style={{ height: 42, display: "grid", placeItems: "center" }}>collecting…</div>}
      <div className="xs faint ell" title={sub}>
        {sub}
      </div>
    </div>
  );
}

/** Spark points from the live metric samples (the newest 40). */
const spark = (samples: MetricSample[], val: (s: MetricSample) => number | null): MiniPoint[] => samples.slice(-40).map((s) => ({ v: val(s), label: hhmmss(s.t) }));

/** The task manager tab of one node. */
export function TaskManager({ node, canManage }: { node: Server; canManage: boolean }) {
  const online = node.status === "online";
  const visible = useVisible();
  const [interval, setIntervalMs] = useState<number>(() => {
    const v = Number(readPref(PREF) ?? NaN);
    return INTERVALS.some((i) => i.ms === v) ? v : 2000;
  });
  const [sub, setSub] = useState<Sub>("processes");
  const polling = online && visible && interval > 0;
  const q = useProcesses(node.id, "cpu", "", online ? (polling ? interval : 0) : false);
  const { samples, volumes } = useNodeMetrics(node.id, polling ? Math.max(interval, 2000) : 0, KEEP);
  const index = useOwnerIndex(node);
  const snap = q.data;
  const s = snap?.summary;
  const windows = s?.os === "windows";
  const latest = samples[samples.length - 1];

  const setIv = (ms: number) => {
    setIntervalMs(ms);
    writePref(PREF, String(ms));
  };

  const tabs: TabDef<Sub>[] = [
    { id: "processes", label: "Processes", icon: <Cpu className="i" />, count: snap ? snap.processes.length : undefined },
    { id: "performance", label: "Performance", icon: <Activity className="i" /> },
    { id: "ports", label: "Ports", icon: <Network className="i" /> },
    { id: "sessions", label: "Sessions", icon: <LogIn className="i" /> },
    { id: "startup", label: "Startup", icon: <Power className="i" /> },
  ];

  const memPct = s?.mem_total ? pct(s.mem_used, s.mem_total) : latest?.mem_total ? pct(latest.mem_used, latest.mem_total) : undefined;
  const diskPct = latest?.disk_total ? pct(latest.disk_used, latest.disk_total) : undefined;

  return (
    <div className="col">
      <div className="row wrap tm-bar">
        {polling ? (
          <Pill tone="acc" className="pulse">
            <Activity className="i" />
            live
          </Pill>
        ) : (
          <Pill>{online ? "paused" : "offline"}</Pill>
        )}
        <span className="xs muted grow" style={{ flexBasis: 240 }}>
          Read from <span className="mono">{windows ? "the Win32 process API" : "/proc"}</span> by the agent. Every action is authorized on the node and written to the audit log.
          {q.dataUpdatedAt ? <span className="faint"> · updated {hhmmss(q.dataUpdatedAt)}</span> : null}
        </span>
        <label className="row xs muted" style={{ gap: 6 }}>
          Refresh
          <Select aria-label="Refresh interval" className="w-auto py-1 text-xs" value={interval} onChange={(e) => setIv(Number(e.target.value))} disabled={!online}>
            {INTERVALS.map((i) => (
              <option key={i.ms} value={i.ms}>
                {i.label}
              </option>
            ))}
          </Select>
        </label>
      </div>

      {!online && <Hint tone="warn">This node is {node.status}. Processes are read live from its agent, so there is nothing to show until it reconnects; actions are unavailable.</Hint>}

      <div className="tm-strip">
        <Cell
          label="CPU"
          value={s ? fmtPct(s.cpu_total) : latest ? fmtPct(latest.cpu) : "—"}
          points={spark(samples, (x) => x.cpu)}
          unit="%"
          color="acc"
          max={100}
          sub={s ? `${s.cpus.length} cores · ${s.load ? `load ${s.load.map((l) => l.toFixed(2)).join(" ")}` : "no load average on Windows"}` : "—"}
        />
        <Cell
          label="Memory"
          value={memPct !== undefined ? fmtPct(memPct) : "—"}
          points={spark(samples, (x) => (x.mem_total ? Math.round(pct(x.mem_used, x.mem_total) * 10) / 10 : null))}
          unit="%"
          color="acc2"
          max={100}
          sub={s ? `${bytes(s.mem_used)} of ${bytes(s.mem_total)}${s.swap_total ? ` · swap ${bytes(s.swap_used)}` : ""}` : "—"}
        />
        <Cell
          label="Disk"
          value={diskPct !== undefined ? fmtPct(diskPct) : "—"}
          points={spark(samples, (x) => (x.disk_total ? Math.round(pct(x.disk_used, x.disk_total) * 10) / 10 : null))}
          unit="%"
          color="vio"
          max={100}
          sub={latest?.disk_total ? `${bytes(latest.disk_used)} of ${bytes(latest.disk_total)} · I/O rates not reported` : "I/O rates not reported"}
        />
        <Cell
          label="Network"
          value={latest ? bytesRate(latest.rx + latest.tx) : "—"}
          points={spark(samples, (x) => Math.round(x.rx + x.tx))}
          unit=" B/s"
          color="ok"
          sub={latest ? `↓ ${bytesRate(latest.rx)} · ↑ ${bytesRate(latest.tx)}` : "—"}
        />
        <div className="tm-cell">
          <div className="xs muted">
            <b>Processes</b>
          </div>
          <div className="tm-big mono">{snap ? snap.matched : "—"}</div>
          <div className="xs faint ell" title="Tasks count threads too; kernel threads are not listed as processes">
            {s ? `${s.tasks} tasks · ${s.running} running · up ${uptime(s.uptime)}` : "—"}
          </div>
        </div>
      </div>

      <TabBar tabs={tabs} value={sub} onChange={setSub} label="Task manager views" />

      {sub === "processes" && <Processes node={node} snapshot={snap} loading={q.isLoading && online} error={q.error} index={index} canManage={canManage} onChanged={() => void q.refetch()} />}
      {sub === "performance" && <Performance summary={s} samples={samples} volumes={volumes} />}
      {sub === "ports" && (
        <Unavailable icon={<Network className="i" />} title="Listening ports are not reported yet">
          The agent does not send its listening sockets (protocol, port, bind address, process) yet. Published container ports are on the <b>Services</b> and <b>Docker</b> tabs.
        </Unavailable>
      )}
      {sub === "sessions" && (
        <Unavailable icon={<LogIn className="i" />} title="Sessions are not reported yet">
          The agent does not list interactive sessions (SSH, RDP, the SFTP gateway) yet. Forge terminal sessions are recorded in the audit log.
        </Unavailable>
      )}
      {sub === "startup" && (
        <Unavailable icon={<Gauge className="i" />} title="Startup items are not reported yet">
          The agent does not list systemd units, <span className="mono">@reboot</span> crontab entries, Run keys or scheduled tasks yet.
        </Unavailable>
      )}
    </div>
  );
}

function Unavailable({ icon, title, children }: { icon: ReactNode; title: string; children: ReactNode }) {
  return (
    <div className="card">
      <FEmpty icon={icon} title={title}>
        {children}
      </FEmpty>
    </div>
  );
}
