import { ISSUE_TEXT, type AgentVersionRow, type UpdateIssue } from "../../api/agentUpdates";

export const nodeLabel = (n: Pick<AgentVersionRow, "display_name" | "hostname">) => n.display_name || n.hostname;

/** A rollout over "every outdated node" includes these. */
export const eligible = (n: AgentVersionRow) => n.verdict === "will_update" || n.verdict === "unknown";

export const issueList = (list: UpdateIssue[]) => list.map((i) => ISSUE_TEXT[i]).join("; ");

/** Where a node's agent stands, for the table's pills. */
export function agentState(n: AgentVersionRow): "current" | "ahead" | "outdated" | "needs reinstall" {
  if (n.outdated) return n.verdict === "needs_reinstall" ? "needs reinstall" : "outdated";
  return n.ahead ? "ahead" : "current";
}

/** Sorts versions as text: 0.0.9, then 0.0.10-rc-01, then 0.0.10. */
export const versionKey = (v: string) => `${v.replace(/\d+/g, (n) => n.padStart(8, "0"))}${v.includes("-") ? "" : "~"}`;
