import { Link } from "@tanstack/react-router";

import type { Service } from "../../api/types";
import { leaseOf, useClusterFabric } from "../IpTag";
import { CopyValue, ErrorNote, Skeleton } from "../ui";
import { Card } from "../ui/forge";

/**
 * **Internal addresses**: the names and the address other services in the
 * cluster reach this one on. They exist only on a cluster network, so
 * without one the card says so instead of showing a name that resolves nowhere.
 */
export function ServiceAddresses({ app, environment, clusterId }: { app: Service; environment: string | undefined; clusterId: string | undefined }) {
  const q = useClusterFabric(clusterId);
  const domain = q.data?.spec?.domain;
  const short = `${app.name}.${environment ?? ""}`;
  const rows =
    domain && environment
      ? [
          { label: "Short name", value: short, hint: "From anywhere in the cluster" },
          { label: "Full name", value: `${short}.${domain}`, hint: "Always unambiguous" },
          { label: "Service IP", value: leaseOf(q.data, "service", app.id), hint: "On the cluster network" },
        ].filter((r): r is { label: string; value: string; hint: string } => !!r.value)
      : [];
  return (
    <Card flush title="Internal addresses" sub="How other services in the cluster reach this one.">
      {clusterId && q.isLoading ? (
        <div className="p-4">
          <Skeleton rows={2} />
        </div>
      ) : clusterId && q.isError ? (
        <ErrorNote error={q.error} />
      ) : rows.length ? (
        <dl className="divide-y divide-line">
          {rows.map((r) => (
            <div key={r.label} className="px-4 py-2.5">
              <dt className="flex items-baseline justify-between gap-2 text-xs">
                <span className="font-medium">{r.label}</span>
                <span className="text-faint">{r.hint}</span>
              </dt>
              <dd className="mt-0.5 flex min-w-0">
                <CopyValue text={r.value} label={r.label} />
              </dd>
            </div>
          ))}
        </dl>
      ) : (
        <p className="px-4 py-4 text-sm-dense text-muted">
          {clusterId ? (
            <>
              This cluster has no cluster network, so the service has no internal name.{" "}
              <Link to="/clusters/$clusterId" params={{ clusterId }} className="text-accent hover:underline">
                Set one up on the cluster
              </Link>
              ; until then, use a node's address and the port.
            </>
          ) : (
            "This environment is not in a cluster, so the service has no internal name. Use a node's address and the port."
          )}
        </p>
      )}
    </Card>
  );
}
