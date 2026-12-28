// The pure parts of a held terminal (D-336): a rule asks for a reason or an
// approval before the shell starts. The frames of the terminal's socket, the
// answer to them, and why a session ended, in words.
import type { RemoteRequest } from "../../api/remoteRequests";
import { oneLine, reasonProblem, statusAt } from "../approvals/requests";

/** The shell waits for this person: a reason, or whether to ask for an approval. */
export interface Held {
  phase: "held";
  needs: "reason" | "approval";
  message: string;
  /** The rules by name. */
  rules: string[];
  reasonRequired: boolean;
  /** They may go past the approval. */
  breakGlass: boolean;
  /** Start on the break-glass step: they chose it while they waited. */
  glass?: boolean;
}

/** The shell waits for somebody else. */
interface Waiting {
  phase: "waiting";
  /** The request's id. */
  request: string;
  /** When it ends without an answer (epoch ms). */
  expiresAt: number | null;
  approved: number;
  needed: number;
  /** They may go past the approval; `held` said so. */
  breakGlass?: boolean;
}

export type Hold = Held | Waiting;

/** The client's answer to `held`. */
export interface HoldAnswer {
  type: "answer";
  reason?: string;
  wait: true;
  minutes?: number;
  break_glass?: true;
}

const num = (v: unknown): number | null => (typeof v === "number" && Number.isFinite(v) ? v : null);

/** A `held` or `waiting` frame normalized; `null` for any other frame. */
export function toHold(frame: unknown): Hold | null {
  const f = (frame && typeof frame === "object" ? frame : {}) as Record<string, unknown>;
  if (f.type === "held") {
    const needs = f.needs === "reason" ? "reason" : "approval";
    return {
      phase: "held",
      needs,
      message: typeof f.message === "string" && f.message ? f.message : needs === "reason" ? "This needs a reason." : "This needs an approval by somebody else.",
      rules: Array.isArray(f.rules) ? f.rules.filter((r): r is string => typeof r === "string" && r !== "") : [],
      reasonRequired: needs === "reason" || f.reason_required === true,
      breakGlass: f.break_glass === true,
    };
  }
  if (f.type === "waiting") return { phase: "waiting", request: typeof f.request === "string" ? f.request : "", expiresAt: num(f.expires_at), approved: num(f.approved) ?? 0, needed: num(f.needed) ?? 1 };
  return null;
}

/** How long an approved shell may stay open. */
export const SHELL_MINUTES = [15, 30, 60, 120, 240, 480] as const;
const DEFAULT_MINUTES = 60;

export interface HoldForm {
  reason: string;
  minutes: number;
}

export const emptyHoldForm = (): HoldForm => ({ reason: "", minutes: DEFAULT_MINUTES });

/** What keeps the answer from being sent, or `null`. */
export const holdProblem = (held: Held, form: HoldForm, breakGlass: boolean): string | null => reasonProblem(form.reason, held.reasonRequired || breakGlass);

/** The answer for a form without a problem. */
export function holdAnswer(held: Held, form: HoldForm, breakGlass: boolean): HoldAnswer {
  const reason = oneLine(form.reason);
  return {
    type: "answer",
    ...(reason ? { reason } : {}),
    wait: true,
    ...(held.needs === "approval" && !breakGlass ? { minutes: form.minutes } : {}),
    ...(breakGlass ? { break_glass: true } : {}),
  };
}

/** The request for this very shell that still waits or was approved. Asking again with its minutes finds it. */
export function liveRequest(mine: readonly RemoteRequest[], at: { server: string; login: string; container?: string }, now: number): RemoteRequest | null {
  const here = (r: RemoteRequest) => (at.container ? r.kind === "container" && r.command === null && r.container === at.container : r.kind === "shell" && r.account === at.login);
  const live = mine.filter((r) => r.node?.id === at.server && r.minutes !== null && here(r) && ["pending", "approved"].includes(statusAt(r, now)));
  return live.find((r) => r.status === "approved") ?? live[0] ?? null;
}

/** Whether a session ends because its approval was for this long, not because an access window closes. */
export const endsWithApproval = (endsAt: number | undefined, approvedUntil: number | null): boolean => !!endsAt && approvedUntil !== null && Math.abs(endsAt - approvedUntil) < 30_000;

const CLOSED: Record<string, string> = {
  window_closed: "Your access window closed.",
  approval_ended: "The time this terminal was approved for is over.",
  blocked_by_rule: "A command rule blocks this.",
  reason_required: "This needs a reason.",
  approval_required: "This needs an approval by somebody else.",
  approval_pending: "The request waits for an approval. Once it is approved, open the same again.",
  approval_denied: "The request was denied.",
  approval_expired: "Nobody answered the request in time.",
  approval_cancelled: "The request was taken back.",
  approval_used: "The approval was used already. Ask again.",
  not_recorded: "This session has to be recorded, and it cannot be.",
};

/** A `closed` frame's reason in words. */
export const closedLine = (reason: string | undefined): string => (reason && Object.hasOwn(CLOSED, reason) ? CLOSED[reason]! : `session ended (${(reason || "closed").replace(/_+/g, " ")})`);
