import type { StoreArea, StoreAreaView, StoreHistory } from "../../api/datastore";

interface AreaText {
  label: string;
  /** What the tables hold. */
  about: string;
}

export const AREAS: Record<StoreArea, AreaText> = {
  configuration: { label: "Configuration", about: "Accounts, nodes, services, sites, secrets and settings" },
  jobs: { label: "Jobs", about: "Jobs and their steps" },
  deployments: { label: "Deployments", about: "Release rollouts and their events" },
  alarms: { label: "Alarms", about: "Alarms and what happened to them" },
  notifications: { label: "Notifications", about: "Alert messages and each attempt to send them" },
  activity: { label: "Live events", about: "The lines of the Live events panel" },
  health_history: { label: "Health history", about: "Past health values of nodes and services" },
  command_log: { label: "Terminal commands", about: "Sessions and the commands typed in them" },
  audit_log: { label: "Audit log", about: "The signed record of every change" },
};

/** What clearing deletes, and what it leaves. */
export const CLEARING: Record<StoreHistory, { noun: string; stays: string }> = {
  jobs: {
    noun: "finished jobs",
    stays: "Queued and running jobs stay. So does the last job of every service, stack and package, and any job a kept deployment or a privileged approval refers to.",
  },
  deployments: {
    noun: "finished deployments",
    stays: "The 10 newest deployments and the last successful one of each service stay. Releases are not touched, so you can still roll back.",
  },
  alarms: { noun: "alarms that are over", stays: "Firing alarms stay, and so do alarms with a message still to send. Older alert statistics no longer count the deleted ones." },
  notifications: { noun: "sent, failed and cancelled messages", stays: "Messages waiting to be sent or held back by a silence stay." },
  activity: { noun: "live events", stays: "Newer events stay." },
  health_history: { noun: "past health values", stays: "The current values stay." },
};

const AGES = [1, 7, 30, 90, 180, 365];

/** The ages to offer, in days, and the one to start with. */
export function ages(min: number): { options: number[]; start: number } {
  const options = AGES.filter((d) => d >= min);
  return { options, start: min < 7 ? min : 90 };
}

export const daysText = (n: number) => (n === 1 ? "1 day" : `${n} days`);

/** What happens to old entries without anybody clearing them. */
export function keptText(a: Pick<StoreAreaView, "area" | "keep_days">): string {
  if (a.keep_days !== null) return daysText(a.keep_days);
  if (a.area === "configuration") return "In use";
  return a.area === "audit_log" ? "Always" : "Until cleared";
}
