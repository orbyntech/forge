// How much of its scope a rule sees now (D-352): a rule about resources that
// report nothing can never fire, so the dialog says which ones those are.
import { Activity, AlertTriangle } from "lucide-react";

import { type RuleCoverage as Coverage, useAlertRule } from "../../api/alerts";
import { useServers } from "../../api/hooks";
import { shortId } from "../../lib/shortId";
import { ago, time } from "../ui";
import { coverageNoun, hiddenCount, missingText } from "./coverage";

/** Names shown before "and N more". */
const SHOWN = 8;

export function RuleCoverage({ ruleId }: { ruleId: string }) {
  const q = useAlertRule(ruleId);
  const c = q.data?.coverage;
  if (!c || !q.data) return null;
  return <CoverageNote coverage={c} noun={coverageNoun(q.data.scope.kind, c.total)} />;
}

function CoverageNote({ coverage: c, noun }: { coverage: Coverage; noun: string }) {
  const servers = useServers().data;
  const nodeName = (id: string) => (Array.isArray(servers) ? servers : []).find((n) => n.id === id)?.hostname ?? shortId(id);
  const missing = c.missing.slice(0, SHOWN);
  const more = c.missing.length - missing.length + hiddenCount(c);

  if (!c.warning) {
    return (
      <p className="flex items-center gap-2 rounded-lg border border-line px-3 py-2 text-xs text-muted">
        <Activity aria-hidden className="size-3.5 shrink-0 text-ok" />
        <span>
          <b className="font-medium text-fg tabular-nums">
            {c.reporting} of {c.total}
          </b>{" "}
          {noun} report this now.
        </span>
      </p>
    );
  }

  return (
    <section aria-label="What this rule sees" className="overflow-hidden rounded-lg border border-line">
      <p className="flex items-start gap-2 bg-warn-soft px-3 py-2 text-xs">
        <AlertTriangle aria-hidden className="mt-0.5 size-3.5 shrink-0 text-warn" />
        <span>{c.warning}</span>
      </p>
      {missing.length > 0 && (
        <ul className="divide-y divide-line text-xs">
          {missing.map((m) => (
            <li key={`${m.resource.id}-${m.server_id ?? ""}`} className="flex min-w-0 items-center gap-2 px-3 py-1.5">
              <span className="min-w-0 truncate font-medium" title={m.name}>
                {m.name}
              </span>
              {m.server_id && m.resource.kind !== "server" && <span className="min-w-0 truncate text-faint">{nodeName(m.server_id)}</span>}
              <span className="ml-auto shrink-0 text-muted" title={m.last_at ? time(m.last_at) : undefined}>
                {missingText(m, ago)}
              </span>
            </li>
          ))}
          {more > 0 && <li className="px-3 py-1.5 text-faint">and {more} more</li>}
        </ul>
      )}
    </section>
  );
}
