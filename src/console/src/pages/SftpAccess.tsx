import { FolderLock } from "lucide-react";
import { useState } from "react";

import { useFleetGrants } from "../api/files";
import { usePrincipals } from "../api/principals";
import { GrantList } from "../components/files/GrantList";
import { QueryState } from "../components/QueryState";
import { Empty, SearchInput, Select } from "../components/ui";
import { useCrumbs } from "../app/crumbs";
import { PageHead } from "../components/ui/forge";

/** Every temporary SFTP access the caller may see, across nodes. */
export function SftpAccess() {
  useCrumbs([{ label: "Tunnels & SFTP", to: "/admin/tunnels" }, { label: "SFTP access" }]);
  const [q, setQ] = useState("");
  const [status, setStatus] = useState("");
  const [server, setServer] = useState("");
  const grants = useFleetGrants(status);
  const who = usePrincipals();
  const all = grants.data ?? [];
  const nodes = [...new Map(all.map((g) => [g.server_id, g.server_name ?? g.server_id])).entries()].sort((a, b) => a[1].localeCompare(b[1]));
  const needle = q.trim().toLowerCase();
  const shown = all.filter(
    (g) =>
      (!server || g.server_id === server) &&
      (!needle || [g.name, g.id, g.created_by, who(g.created_by).name, g.server_name ?? ""].some((f) => f.toLowerCase().includes(needle))),
  );

  return (
    <div className="grid gap-4">
      <PageHead
        title="SFTP access"
        sub="Temporary SFTP access on every node you may see. Edit folders, permissions, restrictions and expiry, reset passwords or revoke access. Issue new access from a node's Files tab."
      />
      <div className="flex flex-wrap items-center gap-2">
        <div className="w-64">
          <SearchInput value={q} onChange={setQ} placeholder="Search name, id, creator, node…" />
        </div>
        <div className="w-48">
          <Select value={server} onChange={(e) => setServer(e.target.value)} aria-label="Node">
            <option value="">All nodes</option>
            {nodes.map(([id, name]) => (
              <option key={id} value={id}>
                {name}
              </option>
            ))}
          </Select>
        </div>
        <div className="w-40">
          <Select value={status} onChange={(e) => setStatus(e.target.value)} aria-label="Status">
            <option value="">Any status</option>
            <option value="active">Active</option>
            <option value="expired">Expired</option>
            <option value="revoked">Revoked</option>
          </Select>
        </div>
      </div>
      <QueryState q={grants} rows={5}>
        {!shown.length ? (
          <Empty icon={<FolderLock className="size-5" />} title={all.length ? "Nothing matches" : "No SFTP access"}>
            {all.length ? "Change the search or filters." : "Issue temporary access from a node's Files tab with SFTP access."}
          </Empty>
        ) : (
          <GrantList grants={shown} showNode onChanged={() => void grants.refetch()} />
        )}
      </QueryState>
    </div>
  );
}
