import { useSetServiceTraffic } from "../../api/hooks";
import type { Service } from "../../api/types";
import { errorText, useToast } from "../../app/toast";
import { Switch } from "../ui";

/**
 * Whether a copy whose health checks fail stays out of the service's
 * endpoints until it passes again, and which copies are out now.
 */
export function UnhealthyCopies({ a, nodeNameOf }: { a: Service; nodeNameOf: (id: string) => string }) {
  const set = useSetServiceTraffic();
  const toast = useToast();
  const t = a.traffic;
  if (!t) return null;

  const out = t.taken_out ?? [];

  return (
    <div className="setrow">
      <div className="grow">
        <b>Take unhealthy copies out of the endpoints</b>
        <p>
          {t.take_out_unhealthy
            ? "A copy whose checks fail gets no requests until they pass again. When every copy fails, all of them keep getting requests."
            : "Off: every copy gets requests, whatever its health checks say. The endpoint tries another copy when one refuses the connection."}
        </p>
        {out.length > 0 && <p className="text-warn">Out now: {out.map((c) => nodeNameOf(c.server_id)).join(", ")}</p>}
      </div>
      <Switch
        checked={t.take_out_unhealthy}
        disabled={set.isPending || a.can_deploy === false}
        onChange={(on) =>
          set.mutate(
            { id: a.id, take_out_unhealthy: on },
            { onSuccess: () => toast(on ? "Unhealthy copies now leave the endpoints" : "Every copy now gets requests"), onError: (e) => toast(errorText(e), "error") },
          )
        }
        label={<span className="sr-only">Take unhealthy copies out of the endpoints</span>}
      />
    </div>
  );
}
