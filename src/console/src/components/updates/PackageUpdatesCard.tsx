import { Link } from "@tanstack/react-router";
import { CircleArrowUp } from "lucide-react";

import { useServers } from "../../api/hooks";
import { useUpdateRows } from "../../api/packageUpdates";
import { nodeName } from "../../api/types";
import { pendingUpdates, updateText } from "../../lib/packageUpdates";
import { Card } from "../ui/forge";
import { UpdateKindBadge } from "./PackageUpdateBadge";
import { shortId } from "../../lib/shortId";

const TOP = 5;

/** Overview: how many package updates wait and the most important ones; nothing when there are none. */
export function PackageUpdatesCard() {
  const list = pendingUpdates(useUpdateRows());
  const nodes = useServers().data ?? [];
  if (!list.length) return null;
  const host = (id: string) => {
    const n = nodes.find((x) => x.id === id);
    return n ? nodeName(n) : shortId(id);
  };
  return (
    <Card
      flush
      title={`${list.length} package update${list.length === 1 ? "" : "s"}`}
      icon={<CircleArrowUp className="i" />}
      aside={
        <Link className="btn sm" to="/apps-updates">
          All updates
        </Link>
      }
    >
      <ul className="divide-y divide-line text-sm-dense">
        {list.slice(0, TOP).map((r) => (
          <li key={r.installation_id}>
            <Link to="/apps-updates" search={{ q: r.name, node: r.server_id }} className="flex min-w-0 items-center gap-2 px-4 py-2 hover:bg-panel-2">
              <span className="min-w-0 flex-1">
                <span className="block truncate" title={`${r.name} on ${host(r.server_id)}`}>
                  <span className="font-medium">{r.name}</span> <span className="text-xs text-muted">on {host(r.server_id)}</span>
                </span>
                <span className="block truncate font-mono text-2xs text-muted tabular-nums" title={`${r.installed} → ${r.candidate}`}>
                  {updateText(r)}
                </span>
              </span>
              <UpdateKindBadge r={r} />
            </Link>
          </li>
        ))}
      </ul>
    </Card>
  );
}
