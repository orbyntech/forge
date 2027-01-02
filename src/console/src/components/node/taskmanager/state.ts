// The words and colours of process states, shared by the list and the drawer.
import type { Proc } from "../../../api/processes";
import { duration, uptime } from "../../../lib/format";
import type { FTone } from "../../ui/forge";

const LINUX_STATE: Record<string, string> = { R: "running", S: "sleeping", D: "disk wait", T: "stopped", t: "traced", Z: "zombie", I: "idle", X: "dead", W: "paging", P: "parked" };

/** Colours of the states worth a look. The others are normal: a process sleeps whenever it waits for work. */
export const STATE_TONE: Record<string, FTone> = { "disk wait": "warn", stopped: "warn", traced: "warn", zombie: "bad", dead: "bad" };

/** The state word of a process: htop's letter spelled out; Windows reports none. */
export const stateOf = (p: Proc) => (p.state ? (LINUX_STATE[p.state] ?? p.state) : "running");

/** CPU time or age in seconds as text; `—` when the agent does not say. */
export const clock = (secs: number | null) => (secs === null ? "—" : secs >= 86_400 ? uptime(secs) : secs > 0 ? duration(secs * 1000) : "0s");

/** A percentage with one decimal, `<0.1%` when there is only a trace. */
export const pctText = (v: number) => (v <= 0 ? "0%" : v < 0.05 ? "<0.1%" : `${v.toFixed(1)}%`);
