import type { SqlOutcome } from "../../api/analyticsQueries";
import { duration } from "../ui";

/** The rows of a query, in a table that scrolls on its own. */
export function SqlResult({ outcome, ms }: { outcome: SqlOutcome; ms: number }) {
  if (outcome.kind !== "rows") {
    const n = `${outcome.rows.toLocaleString()} ${outcome.rows === 1 ? "row" : "rows"}`;
    return (
      <p className="border-t border-line px-4 py-2 text-sm-dense" role="status">
        {outcome.kind === "deleted" ? `Deleted ${n} from ` : `${outcome.rows ? n : "No rows"} match in `}
        <code className="font-mono text-xs">{outcome.table}</code>. <span className="text-muted">{duration(ms)}</span>
      </p>
    );
  }
  return (
    <div className="border-t border-line">
      <p className="px-4 py-1.5 text-xs text-muted" role="status">
        {outcome.rows.length.toLocaleString()} {outcome.rows.length === 1 ? "row" : "rows"} · {duration(ms)}
        {outcome.truncated && <span className="text-warn"> · there are more; add a condition or a LIMIT</span>}
      </p>
      {outcome.rows.length > 0 && (
        <div className="max-h-[420px] overflow-auto border-t border-line">
          <table className="w-full text-left font-mono text-[12px]">
            <thead className="sticky top-0 bg-panel-2 text-muted">
              <tr>
                {outcome.columns.map((c, i) => (
                  <th key={i} className="px-3 py-1.5 font-medium whitespace-nowrap" title={c.kind}>
                    {c.name}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody className="divide-y divide-line">
              {outcome.rows.map((r, i) => (
                <tr key={i} className="align-top">
                  {r.map((v, j) => (
                    <td key={j} className="max-w-[480px] px-3 py-1 break-words whitespace-pre-wrap select-text">
                      {v ?? <span className="text-faint">NULL</span>}
                    </td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </div>
  );
}
