import type { Site } from "../../api/ingress";
import { Status, ago, time } from "../ui";

/** An endpoint's edges with the result of the last Apply or Remove, and what the node warned about. */
export function EdgeApplyStatus({ site, host }: { site: Site; host: (id: string) => string }) {
  if (site.config.edges.length === 0) return <p className="text-xs text-muted">Not on any edge yet.</p>;

  return (
    <ul className="space-y-1">
      {site.config.edges.map((e) => {
        const st = site.edge_status[e];
        return (
          <li key={e} className="text-xs">
            <div className="flex min-w-0 items-center gap-2">
              <Status value={st?.status === "applied" ? "online" : st?.status === "failed" ? "failed" : "pending"} />
              <span className="w-36 truncate font-medium" title={host(e)}>
                {host(e)}
              </span>
              <span className="text-faint" title={st?.updated_at ? time(st.updated_at) : undefined}>
                {st?.updated_at ? ago(st.updated_at) : "never applied"}
              </span>
              {st?.error && (
                <span className="min-w-0 flex-1 truncate text-bad" title={st.error}>
                  {st.error}
                </span>
              )}
            </div>
            {st?.warnings?.map((w) => (
              <p key={w} className="mt-1 break-words text-warn">
                {w}
              </p>
            ))}
          </li>
        );
      })}
    </ul>
  );
}
