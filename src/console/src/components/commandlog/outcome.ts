// How a session ended, in words. A command without an exit status is "not
// known", never "failed": it may have done all of its work.
import type { TerminalSession } from "../../api/commandLog";
import type { FTone } from "../ui/forge";

const REASONS: Record<string, string> = {
  exited: "It ended by itself.",
  shell_exited: "The shell was closed on the node, for example with exit.",
  client_closed: "The person closed the connection.",
  client_gone: "The connection to the person was lost.",
  idle_timeout: "Nothing happened in it for too long.",
  max_lifetime: "It ran longer than a session may last.",
  window_closed: "The access window closed.",
  approval_ended: "The time it was approved for was over.",
  blocked_by_rule: "A command rule blocks it, so it did not start.",
  reason_required: "A command rule asks for a reason, so it did not start.",
  approval_required: "It needs an approval, so it did not start.",
  approval_used: "Its approval was used already, so it did not start.",
  session_ended: "The person's access ended.",
  revoked: "Somebody ended the session.",
  connect_failed: "The node could not be reached, so it did not start.",
  not_audited: "It could not be entered in the audit log, so it did not start.",
  not_recorded: "It had to be recorded and could not be, so it did not start or was ended.",
  refused: "Docker refused to start it.",
  detached: "It was started in the background, and Forge did not follow it.",
  server_restarted: "The Forge server restarted while it ran.",
};

/** Why a session ended. An unknown reason keeps the server's words. */
export function outcomeReason(reason: string): string {
  if (!reason) return "The server did not say how it ended.";
  return REASONS[reason] ?? `Forge says: ${reason.replace(/_+/g, " ").trim()}.`;
}

interface SentResult {
  label: string;
  tone: FTone;
  /** One or two sentences, for the tooltip and the drawer. */
  why: string;
}

/** What became of a command somebody sent. */
export function sentResult(s: Pick<TerminalSession, "ended_at" | "outcome">): SentResult {
  const { outcome } = s;
  if (!outcome && !s.ended_at) return { label: "Running", tone: "acc", why: "It has not ended yet." };
  if (!outcome) return { label: "Not known", tone: "warn", why: "This entry does not say how the command ended." };

  const { exit_status: exit, reason } = outcome;
  if (exit === null) {
    const why = reason === "exited" ? "It ended, but no exit status came back." : outcomeReason(reason);
    return { label: "Not known", tone: "warn", why: `${why} The exit status is not known.` };
  }
  return exit === 0 ? { label: "0", tone: "ok", why: "Exit status 0: the command says that it worked." } : { label: String(exit), tone: "bad", why: `Exit status ${exit}: the command says that it did not work.` };
}
