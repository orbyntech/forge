// Logins no grant covered while grants only report (D-333), each with the
// grant that would cover it one click away.
import { Link } from "@tanstack/react-router";
import { Plus } from "lucide-react";

import type { LoginFinding, Named } from "../../api/loginGrants";
import { DataTable, type Column } from "../ui/datatable";
import { ago, time } from "../ui";
import { reasonText } from "./loginGrants";

/** A person or group, linked to their access. */
export function GranteeLink({ who }: { who: Named }) {
  if (!who.id) return <span className="faint">{who.name}</span>;
  return (
    <Link to="/team" search={{ tab: "access", view: who.kind === "group" ? "groups" : "users", id: who.id }} className="block min-w-0 truncate font-medium hover:text-accent" title={who.name}>
      {who.name}
    </Link>
  );
}

const account = (f: LoginFinding) => f.account || "—";

export function LoginFindings({ findings, onGrant }: { findings: LoginFinding[]; onGrant: (f: LoginFinding) => void }) {
  const columns: Column<LoginFinding>[] = [
    { id: "person", header: "Person", sort: (f) => f.user.name.toLowerCase(), cell: (f) => <GranteeLink who={f.user} /> },
    {
      id: "node",
      header: "Node",
      sort: (f) => f.node.name.toLowerCase(),
      cell: (f) =>
        f.node.id ? (
          <Link to="/nodes/$nodeId" params={{ nodeId: f.node.id }} className="block min-w-0 truncate hover:text-accent" title={f.node.name}>
            {f.node.name}
          </Link>
        ) : (
          <span className="faint">—</span>
        ),
    },
    { id: "account", header: "Account", sort: account, cell: (f) => <span className={f.account ? "mono" : "faint"}>{account(f)}</span> },
    { id: "why", header: "Why", sort: (f) => reasonText(f.reason), cell: (f) => <span className="sm muted">{reasonText(f.reason)}</span> },
    { id: "times", header: "Times", right: true, sort: (f) => -f.count, cell: (f) => <span className="font-mono text-2xs tabular-nums">{f.count}</span> },
    {
      id: "last",
      header: "Last seen",
      sort: (f) => -(f.last_at ?? 0),
      cell: (f) =>
        f.last_at ? (
          <span className="sm muted" title={time(f.last_at)}>
            {ago(f.last_at)}
          </span>
        ) : (
          <span className="faint">—</span>
        ),
    },
    {
      id: "act",
      header: "",
      label: "Actions",
      right: true,
      width: "90px",
      cell: (f) => (
        <button type="button" className="btn sm" onClick={() => onGrant(f)} disabled={!f.user.id || !f.node.id} aria-label={`Add a grant for ${f.user.name} on ${f.node.name}`}>
          <Plus className="i" />
          Grant
        </button>
      ),
    },
  ];

  return (
    <DataTable
      title="Logins without a grant"
      sub="Counted when they happened. A line stays after you add a grant for it, but its count stops."
      rows={findings}
      rowKey={(f) => `${f.user.id}|${f.node.id}|${f.account}|${f.reason}`}
      columns={columns}
      noun="kinds of login"
      storageKey="login-findings"
      sort="last"
      dense
      placeholder="Search person, node or account"
      text={(f) => `${f.user.name} ${f.node.name} ${f.account} ${reasonText(f.reason)}`}
      facets={[
        { label: "Node", get: (f) => f.node.name },
        { label: "Why", get: (f) => reasonText(f.reason) },
      ]}
    />
  );
}
