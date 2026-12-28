// Every login grant the caller may see (D-333), with remove.
import { KeyRound, Plus, Trash2, User, Users } from "lucide-react";
import { useState } from "react";

import { type LoginGrant, type Named, useDeleteLoginGrant } from "../../api/loginGrants";
import { errorText, useToast } from "../../app/toast";
import { LevelChip, ScopeLink, type ScopeIndex, kindLabel, scopePath } from "../access/scopes";
import { PrincipalName } from "../PrincipalName";
import { DataTable, type Column } from "../ui/datatable";
import { FEmpty, Pill, Pop } from "../ui/forge";
import { Confirm, RowMenu, ago, time } from "../ui";
import { GranteeLink } from "./LoginFindings";

const andList = new Intl.ListFormat("en", { type: "conjunction" });

/** What a grant gives, for a sentence and for the search. */
const givesText = (g: LoginGrant) => andList.format([...g.accounts, ...(g.any_account ? ["any ordinary account"] : []), ...(g.ssh_tunnel ? ["SSH port tunnels"] : [])]);

export function LoginGrantsTable({ grants, error, idx, enforced, onAdd }: { grants: LoginGrant[]; error: unknown; idx: ScopeIndex; enforced: boolean; onAdd: () => void }) {
  const [removing, setRemoving] = useState<LoginGrant | null>(null);
  /** The path where the console knows the place, else the name the server sent. */
  const place = (s: Named) => (idx.byKey.has(`${s.kind}:${s.id}`) ? scopePath(idx, s) : s.name);

  const columns: Column<LoginGrant>[] = [
    {
      id: "who",
      header: "Who",
      sort: (g) => g.grantee.name.toLowerCase(),
      cell: (g) => (
        <span className="flex min-w-0 items-center gap-1.5">
          {g.grantee.kind === "group" ? <Users className="size-3.5 shrink-0 text-faint" aria-label="Group" /> : <User className="size-3.5 shrink-0 text-faint" aria-label="Person" />}
          <GranteeLink who={g.grantee} />
        </span>
      ),
    },
    {
      id: "where",
      header: "Where",
      sort: (g) => `${g.scope.kind} ${place(g.scope)}`.toLowerCase(),
      cell: (g) => (
        <span className="flex min-w-0 items-center gap-1.5">
          <LevelChip kind={g.scope.kind} />
          <ScopeLink idx={idx} scope={g.scope} text={place(g.scope)} />
        </span>
      ),
    },
    {
      id: "accounts",
      header: "Accounts",
      cell: (g) =>
        g.accounts.length || g.any_account ? (
          <span className="flex flex-wrap gap-1">
            {g.accounts.map((a) => (
              <Pill key={a} tone="line" className="mono">
                {a}
              </Pill>
            ))}
            {g.any_account && (
              <Pill tone="acc" title="Every other account the node reports, but never root, one with full sudo or one in the docker group">
                any ordinary
              </Pill>
            )}
          </span>
        ) : (
          <span className="faint">—</span>
        ),
    },
    { id: "default", header: "Default", sort: (g) => g.default_account ?? "", cell: (g) => (g.default_account ? <span className="mono sm">{g.default_account}</span> : <span className="faint">—</span>) },
    { id: "commands", header: "Commands", sort: (g) => g.commands.length, cell: (g) => <Commands grant={g} /> },
    {
      id: "tunnel",
      header: "SSH tunnel",
      sort: (g) => (g.ssh_tunnel ? 0 : 1),
      cell: (g) =>
        g.ssh_tunnel ? (
          <Pill tone="warn" title="Through a tunnel to the SSH port Forge sees neither the account nor the commands">
            allowed
          </Pill>
        ) : (
          <span className="sm muted">no</span>
        ),
    },
    {
      id: "expires",
      header: "Expires",
      sort: (g) => g.expires_at ?? Number.MAX_SAFE_INTEGER,
      cell: (g) =>
        g.expired ? (
          <Pill tone="bad" title={time(g.expires_at)}>
            expired
          </Pill>
        ) : g.expires_at ? (
          <span className="sm" title={time(g.expires_at)}>
            {ago(g.expires_at)}
          </span>
        ) : (
          <span className="sm muted">never</span>
        ),
    },
    {
      id: "created",
      header: "Created",
      sort: (g) => -(g.created_at ?? 0),
      cell: (g) => (
        <span className="sm muted" title={g.created_at ? time(g.created_at) : undefined}>
          {g.created_at ? ago(g.created_at) : "—"}
        </span>
      ),
    },
    { id: "by", header: "Created by", hidden: true, cell: (g) => <PrincipalName value={g.created_by} className="sm muted" /> },
    {
      id: "act",
      header: "",
      label: "Actions",
      right: true,
      width: "48px",
      cell: (g) => <RowMenu label={`Actions for the grant of ${g.grantee.name}`} actions={[{ label: "Remove", icon: Trash2, danger: true, onSelect: () => setRemoving(g) }]} />,
    },
  ];

  return (
    <>
      <DataTable
        title="Login grants"
        sub="The accounts people and groups may use, on top of a role that includes terminals."
        rows={grants}
        rowKey={(g) => g.id}
        columns={columns}
        error={error}
        noun="grants"
        storageKey="login-grants"
        sort="who"
        dense
        placeholder="Search person, place or account"
        text={(g) => `${g.grantee.name} ${place(g.scope)} ${givesText(g)} ${g.commands.join(" ")}`}
        facets={[
          { label: "Status", get: (g) => (g.expired ? "Expired" : "Active") },
          { label: "For", get: (g) => (g.grantee.kind === "group" ? "Groups" : "People") },
          { label: "Where", get: (g) => kindLabel(g.scope.kind) },
        ]}
        actions={
          <button type="button" className="btn sm pri" onClick={onAdd} title="Add login grant">
            <Plus className="i" />
            <span>Grant</span>
          </button>
        }
        empty={
          <FEmpty
            icon={<KeyRound className="i" />}
            title="No login grants yet"
            action={
              <button type="button" className="btn pri" onClick={onAdd}>
                Add login grant
              </button>
            }
          >
            {enforced ? "Nobody can open a terminal on a node until you add one." : "Add them before you enforce, so that nobody is locked out."}
          </FEmpty>
        }
      />
      {removing && <RemoveGrant grant={removing} place={place(removing.scope)} enforced={enforced} onClose={() => setRemoving(null)} />}
    </>
  );
}

/** "all" (and a shell), or the number of listed commands with the list behind it. */
function Commands({ grant }: { grant: LoginGrant }) {
  const n = grant.commands.length;
  if (!n) return grant.accounts.length || grant.any_account ? (
      <span className="sm muted" title="Every command, and a shell">
        all
      </span>
    ) : (
      <span className="faint">—</span>
    );
  return (
    <Pop
      width={340}
      trigger={
        <button type="button" className="sm rounded underline decoration-dotted underline-offset-2 hover:text-accent" title={grant.commands.join("\n")}>
          only {n} listed
        </button>
      }
    >
      <div className="pop-h">
        <b>Only these commands, no shell</b>
      </div>
      <ul className="pop-b space-y-1">
        {grant.commands.map((c) => (
          <li key={c} className="font-mono text-2xs break-all select-all">
            {c}
          </li>
        ))}
      </ul>
    </Pop>
  );
}

function RemoveGrant({ grant, place, enforced, onClose }: { grant: LoginGrant; place: string; enforced: boolean; onClose: () => void }) {
  const remove = useDeleteLoginGrant();
  const toast = useToast();
  return (
    <Confirm
      open
      onOpenChange={(o) => !o && !remove.isPending && onClose()}
      title="Remove login grant?"
      body={
        <>
          <p>
            <b className="text-fg">{grant.grantee.name}</b> loses <b className="text-fg">{givesText(grant) || "this grant"}</b> on <b className="text-fg">{place}</b>, unless another grant gives the same.
          </p>
          <p className="mt-2">{grant.expired ? "The grant has expired already, so nothing changes." : enforced ? "Open sessions that need it end shortly." : "Grants only report for now, so they can still connect."}</p>
        </>
      }
      confirmLabel="Remove"
      busy={remove.isPending}
      onConfirm={() =>
        remove.mutate(grant.id, {
          onSuccess: () => {
            toast("Login grant removed");
            onClose();
          },
          onError: (e) => toast(errorText(e), "error"),
        })
      }
    />
  );
}
