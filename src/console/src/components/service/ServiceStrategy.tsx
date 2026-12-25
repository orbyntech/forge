import { useState } from "react";

import { ApiError } from "../../api/client";
import { useSetDeployStrategy } from "../../api/hooks";
import type { Service } from "../../api/types";
import { errorText, useToast } from "../../app/toast";
import { Confirm, Switch } from "../ui";

/** The server refuses until this is confirmed: other services use the container name that goes away. */
const NAME_IN_USE = "container_name_in_use";

/**
 * Whether Deploy, webhooks and watched tags roll the service out with its
 * release strategy, or replace its copy in place.
 */
export function ServiceStrategy({ a }: { a: Service }) {
  const set = useSetDeployStrategy();
  const toast = useToast();
  const [warning, setWarning] = useState<string>();
  const s = a.deploy_strategy;
  if (!s) return null;

  const change = (follow: boolean, allowNameChange = false) =>
    set.mutate(
      { id: a.id, follow, allowNameChange },
      {
        onSuccess: () => {
          setWarning(undefined);
          toast(follow ? "Deploys now use the release strategy" : "Deploys now replace the service in place");
        },
        onError: (e) => {
          if (follow && e instanceof ApiError && e.code === NAME_IN_USE) setWarning(e.message);
          else toast(errorText(e), "error");
        },
      },
    );

  return (
    <div className="setrow">
      <div className="grow">
        <b>Use the release strategy</b>
        <p>
          {s.active
            ? `Deploy, webhooks and watched tags start a ${s.strategy} release. If it can't run, the deploy is refused with the reason.`
            : s.mode === "auto"
              ? "Turns on by itself once an endpoint routes to this service. Until then a deploy replaces the running copy in place."
              : "Off: Deploy, webhooks and watched tags replace the running copy in place, with a short interruption."}
        </p>
      </div>
      <Switch checked={s.active} disabled={set.isPending || a.can_deploy === false} onChange={(on) => change(on)} label={<span className="sr-only">Use the release strategy</span>} />
      {warning && (
        <Confirm
          open
          onOpenChange={(o) => !o && setWarning(undefined)}
          title="Other services use this container name"
          body={warning}
          confirmLabel="Turn on anyway"
          busy={set.isPending}
          onConfirm={() => change(true, true)}
        />
      )}
    </div>
  );
}
