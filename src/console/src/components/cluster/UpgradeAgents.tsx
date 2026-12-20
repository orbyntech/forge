// "Upgrade agents" on a cluster's header: updates the outdated agents of the
// cluster's nodes after a confirmation that names them. Disabled, with the
// reason, when nothing is outdated or the server has no version list.
import { Download, Loader2 } from "lucide-react";
import { useState } from "react";

import { ISSUE_TEXT, useAgentVersions, useUpdateAgents, type AgentVersionRow } from "../../api/agentUpdates";
import type { Server as Node } from "../../api/types";
import { errorText, useToast } from "../../app/toast";
import { Confirm } from "../ui";

const label = (n: AgentVersionRow) => n.display_name || n.hostname;
const ready = (n: AgentVersionRow) => n.outdated && (n.verdict === "will_update" || n.verdict === "unknown");

/** The header button and its confirmation. */
export function UpgradeAgents({ nodes }: { nodes: Node[] }) {
  const q = useAgentVersions();
  const toast = useToast();
  const [open, setOpen] = useState(false);
  const ids = new Set(nodes.map((n) => n.id));
  const rows = (q.data?.nodes ?? []).filter((n) => ids.has(n.id));
  const go = rows.filter(ready);
  const blocked = rows.filter((n) => n.outdated && !ready(n));
  const update = useUpdateAgents({
    onSuccess: (r) => {
      const ok = Array.isArray(r?.jobs) ? r.jobs.length : 0;
      const refused = Array.isArray(r?.refused) ? r.refused : [];
      toast(`${ok} agent update${ok === 1 ? "" : "s"} started${refused.length ? ` · ${refused.length} refused: ${refused[0]?.error ?? ""}` : ""}`, refused.length ? "error" : undefined);
      setOpen(false);
    },
    onError: (e) => toast(errorText(e), "error"),
  });

  const why = q.isError
    ? "Agent versions are unavailable"
    : q.isLoading
      ? "Checking agent versions…"
      : go.length
        ? `Update ${go.length} agent${go.length === 1 ? "" : "s"} to ${q.data?.target || "the latest version"}`
        : blocked.length
          ? `${blocked.length} outdated agent${blocked.length === 1 ? "" : "s"} need a reinstall; see Forge updates`
          : `Every agent in this cluster is current${q.data?.target ? ` (${q.data.target})` : ""}`;

  return (
    <>
      <span title={why}>
        <button type="button" className="btn" disabled={!go.length || update.isPending} onClick={() => setOpen(true)} aria-label={`Upgrade agents. ${why}`}>
          {update.isPending ? <Loader2 className="i animate-spin" /> : <Download className="i" />}
          Upgrade agents
          {go.length > 0 && <span className="badge b-acc">{go.length}</span>}
        </button>
      </span>
      {open && (
        <Confirm
          open
          onOpenChange={(o) => !o && !update.isPending && setOpen(false)}
          title={`Upgrade ${go.length} agent${go.length === 1 ? "" : "s"}?`}
          confirmLabel="Upgrade"
          busy={update.isPending}
          onConfirm={() => update.mutate(go.map((n) => n.id))}
          body={
            <div className="col" style={{ gap: 6 }}>
              <p>
                Updates the agent to <b className="mono">{q.data?.target || "the latest version"}</b> on {go.map(label).join(", ")}.
              </p>
              <p className="muted">What happens:</p>
              <ol className="sm" style={{ paddingLeft: 18, margin: 0 }}>
                <li>Each node downloads the verified agent build and restarts its agent.</li>
                <li>Services keep running; the node shows offline for a few seconds while it reconnects.</li>
                <li>A node that does not reconnect rolls back to its old agent on its own.</li>
              </ol>
              {blocked.length > 0 && (
                <p className="t-warn">
                  Not included: {blocked.map((n) => `${label(n)} (${n.reasons.map((r) => ISSUE_TEXT[r]).join("; ") || "needs a reinstall"})`).join(", ")}.
                </p>
              )}
            </div>
          }
        />
      )}
    </>
  );
}
