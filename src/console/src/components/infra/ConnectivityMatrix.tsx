// Node × node reachability from the combined probe results
// (`GET /connectivity`), as the redesign's `.mx` matrix.
import type { FleetLink } from "../../api/infra";
import { nodeName, type Server } from "../../api/types";
import { ago } from "../ui";

/** The link from `a` to `b`, else the reverse one. */
export const linkBetween = (links: FleetLink[], a: string, b: string) => links.find((l) => l.from === a && l.to === b) ?? links.find((l) => l.from === b && l.to === a);

/** A matrix of the given nodes; cells show latency, ✕ for down, — for never probed. */
export function ConnectivityMatrix({ nodes, links }: { nodes: Server[]; links: FleetLink[] }) {
  if (nodes.length < 2) return <p className="sm muted">Connectivity needs at least two nodes.</p>;
  return (
    <div className="tscroll">
      <table className="mx" aria-label="Node to node connectivity">
        <thead>
          <tr>
            <th />
            {nodes.map((n) => (
              <th key={n.id} scope="col" title={nodeName(n)}>
                <span className="trunc" style={{ display: "inline-block", maxWidth: 80 }}>
                  {nodeName(n)}
                </span>
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {nodes.map((a) => (
            <tr key={a.id}>
              <th scope="row" className="rh" title={nodeName(a)}>
                <span className="trunc" style={{ display: "inline-block", maxWidth: 120 }}>
                  {nodeName(a)}
                </span>
              </th>
              {nodes.map((b) => {
                if (a.id === b.id) return <td key={b.id} className="self" title="same node" />;
                const l = linkBetween(links, a.id, b.id);
                const when = l?.checked_at ? ` · checked ${ago(l.checked_at)}` : "";
                if (!l) return <td key={b.id} className="na" title={`${nodeName(a)} → ${nodeName(b)}: not probed yet`}>—</td>;
                if (!l.ok)
                  return (
                    <td key={b.id} className="bad" title={`${nodeName(a)} → ${nodeName(b)}: unreachable${when}`}>
                      ✕
                    </td>
                  );
                const ms = l.latency_ms;
                return (
                  <td key={b.id} className={`ok ${ms !== undefined && ms > 20 ? "slow" : ""}`} title={`${nodeName(a)} → ${nodeName(b)}: reachable${ms !== undefined ? `, ${ms} ms` : ""}${when}`}>
                    {ms === undefined ? "ok" : ms < 10 ? ms.toFixed(1) : Math.round(ms)}
                  </td>
                );
              })}
            </tr>
          ))}
        </tbody>
      </table>
      <div className="legend xs muted mt">
        <span className="row">
          <span className="dot t-ok" />
          reachable · latency in ms
        </span>
        <span className="row">
          <span className="dot t-warn" />
          slow (over 20 ms)
        </span>
        <span className="row">
          <span className="dot t-bad" />
          unreachable
        </span>
        <span className="row">
          <span className="dot" />
          not probed
        </span>
      </div>
    </div>
  );
}
