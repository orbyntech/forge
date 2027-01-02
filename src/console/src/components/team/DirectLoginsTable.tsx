// Accounts that can log in to a node over SSH without Forge (D-338): keys
// placed by hand and passwords. Forge only shows them.
import { Link } from "@tanstack/react-router";
import { ServerCog } from "lucide-react";

import { type DirectAccount, type DirectNode, useDirectLogins } from "../../api/directLogins";
import { type Column, DataTable } from "../ui/datatable";
import { FEmpty, Pill, Pop } from "../ui/forge";
import { DIRECT, type DirectState, directState, waysText } from "./directLogins";

/** Accounts in one row; the rest opens. */
const SHOWN = 6;
const ORDER: DirectState[] = ["open", "unknown", "none"];

const Account = ({ a }: { a: DirectAccount }) => (
  <Pill tone={a.password ? "warn" : "line"} title={a.password ? "A password works, so it can be guessed or passed on" : undefined}>
    <span className="font-mono">{a.name}</span> <span className="opacity-75">{waysText(a)}</span>
  </Pill>
);

function Accounts({ n }: { n: DirectNode }) {
  const state = directState(n);
  if (state !== "open")
    return (
      <span className={state === "unknown" ? "sm t-warn" : "sm muted"} title={DIRECT[state].why}>
        {DIRECT[state].label}
      </span>
    );
  const all = n.accounts ?? [];
  return (
    <span className="flex flex-wrap items-center gap-1">
      {all.slice(0, SHOWN).map((a, i) => (
        <Account key={`${a.name}${i}`} a={a} />
      ))}
      {all.length > SHOWN && (
        <Pop
          width={320}
          trigger={
            <button type="button" className="sm rounded underline decoration-dotted underline-offset-2 hover:text-accent">
              {all.length - SHOWN} more
            </button>
          }
        >
          <div className="pop-h">
            <b>Accounts on {n.node.name}</b>
          </div>
          <div className="pop-b flex flex-wrap gap-1">
            {all.map((a, i) => (
              <Account key={`${a.name}${i}`} a={a} />
            ))}
          </div>
        </Pop>
      )}
    </span>
  );
}

const columns: Column<DirectNode>[] = [
  {
    id: "node",
    header: "Node",
    sort: (n) => n.node.name.toLowerCase(),
    cell: (n) => (
      <Link to="/nodes/$nodeId" params={{ nodeId: n.node.id }} className="block max-w-60 min-w-0 truncate font-medium hover:text-accent" title={n.node.name}>
        {n.node.name}
      </Link>
    ),
  },
  { id: "accounts", header: "Accounts", sort: (n) => `${ORDER.indexOf(directState(n))} ${String(10_000 - (n.accounts?.length ?? 0)).padStart(5, "0")}`, cell: (n) => <Accounts n={n} /> },
];

export function DirectLoginsTable() {
  const q = useDirectLogins();
  if (q.data?.available === false) return null;
  return (
    <DataTable
      title="Logins without Forge"
      sub="Accounts with an SSH key or a password on the node. Login grants, rules and recordings do not cover these logins. As each node last said, at most a day ago."
      rows={q.data?.items ?? []}
      rowKey={(n) => n.node.id}
      columns={columns}
      loading={q.isPending}
      error={q.error}
      noun="nodes"
      storageKey="direct-logins"
      sort="accounts"
      dense
      placeholder="Search node or account"
      text={(n) => `${n.node.name} ${(n.accounts ?? []).map((a) => a.name).join(" ")}`}
      facets={[{ label: "State", get: (n) => DIRECT[directState(n)].label }]}
      empty={
        <FEmpty icon={<ServerCog className="i" />} title="No nodes to show">
          Nodes on which you manage access are listed here.
        </FEmpty>
      }
    />
  );
}
