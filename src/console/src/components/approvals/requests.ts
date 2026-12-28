// The pure parts of requests on nodes (D-336): what somebody asks for, what
// is still needed and where a request stands, in words.
import type { RemoteNeed, RemoteRequest } from "../../api/remoteRequests";
import type { FTone } from "../ui/forge";

/** The longest reason or note, in characters. */
export const LONGEST_REASON = 500;

const plural = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;

/** `30 minutes`, `2 hours`, `1 hour 30 minutes`. */
export function minutesText(minutes: number): string {
  const h = Math.floor(minutes / 60);
  const m = minutes % 60;
  return [h ? plural(h, "hour") : "", m || !h ? plural(m, "minute") : ""].filter(Boolean).join(" ");
}

/** `30 more minutes`, `1 more hour`. */
export function moreText(minutes: number): string {
  return minutesText(minutes).replace(" ", " more ");
}

/** `4m 12s`, `1h 05m`; `—` when unknown. */
export function leftText(until: number | null, now: number): string {
  if (until === null) return "—";
  const s = Math.max(0, Math.round((until - now) / 1000));
  const two = (n: number) => String(n).padStart(2, "0");
  if (s < 60) return `${s}s`;
  return s < 3600 ? `${Math.floor(s / 60)}m ${two(s % 60)}s` : `${Math.floor(s / 3600)}h ${two(Math.floor((s % 3600) / 60))}m`;
}

/** Where a request stands at `now`: past its time it has ended, even before the next poll. */
export const statusAt = (r: Pick<RemoteRequest, "status" | "expires_at">, now: number): string =>
  (r.status === "pending" || r.status === "approved") && r.expires_at !== null && r.expires_at <= now ? "expired" : r.status;

const STATUS: Record<string, { label: string; tone: FTone }> = {
  pending: { label: "Waiting", tone: "warn" },
  approved: { label: "Approved", tone: "ok" },
  used: { label: "Used", tone: "ok" },
  denied: { label: "Denied", tone: "bad" },
  cancelled: { label: "Taken back", tone: "" },
  expired: { label: "Expired", tone: "" },
};

/** The word and tone of a status; an unknown one keeps the server's word. */
export const statusWord = (status: string): { label: string; tone: FTone } => STATUS[status] ?? { label: status.replace(/_+/g, " ") || "Unknown", tone: "" };

/** What is asked for, without the person: `30 more minutes on lab-a`, `A shell as deploy on lab-a`. */
export function requestTitle(r: Pick<RemoteRequest, "kind" | "minutes" | "account" | "container" | "command" | "node">): string {
  const on = r.node ? ` on ${r.node.name}` : "";
  const as = r.account ? ` as ${r.account}` : "";
  switch (r.kind) {
    case "extension":
      return `${r.minutes ? moreText(r.minutes) : "More time"}${on}`;
    case "shell":
      return `A shell${as}${on}`;
    case "container":
      return `${r.command === null ? "A shell" : "A command"} in ${r.container || "a container"}${on}`;
    case "command":
      return `A command${as}${on}`;
    default:
      return `${r.kind.replace(/_+/g, " ") || "A request"}${as}${on}`;
  }
}

/** Whether the request is for a shell, in which anything can be run. */
export const isShellRequest = (r: Pick<RemoteRequest, "kind" | "command">): boolean => r.kind === "shell" || (r.kind === "container" && r.command === null);

/** `2 approvals`, `1 approval from dba`. */
export const needText = (n: RemoteNeed): string => `${plural(n.approvers, "approval")}${n.group ? ` from ${n.group.name}` : ""}`;

/** `1 of 2 approved`. The largest need counts: each approval counts for every rule. */
export function approvedText(r: Pick<RemoteRequest, "needs" | "decisions">): string {
  const needed = Math.max(1, ...r.needs.map((n) => n.approvers));
  return `${r.decisions.filter((d) => d.approve).length} of ${needed} approved`;
}

/** What follows from approving, for the one who decides. */
export function afterApproval(r: RemoteRequest, useMinutes: number | null): string[] {
  const who = r.requester.name;
  if (r.kind === "extension")
    return [`${who} gets the same access${r.node ? ` on ${r.node.name}` : ""} again${r.minutes ? `, for ${minutesText(r.minutes)} from the approval` : ""}. It ends by itself.`];

  const start = `${who} can start exactly this, once${useMinutes ? `, within ${minutesText(useMinutes)}` : ""}. Nothing starts by itself.`;
  if (!isShellRequest(r)) return [start, "Another command, node, account or input needs another approval."];
  return [start, `${r.minutes ? `The shell closes after ${minutesText(r.minutes)}. ` : ""}Any command can be typed in it, and nobody is asked again.`];
}

/** What is wrong with a reason or note, or `null`; an empty one is wrong only when it is needed. */
export function reasonProblem(text: string, needed: boolean, what = "reason"): string | null {
  const t = text.trim();
  if (!t) return needed ? `Give a ${what}` : null;
  if ([...t].length > LONGEST_REASON) return `The ${what} is longer than ${LONGEST_REASON} characters`;
  return null;
}

/** A reason as one line: the server takes no line breaks or tabs. */
export const oneLine = (text: string): string => text.replace(/[\p{Cc}\s]+/gu, " ").trim();
