import { useState } from "react";

import { ApiError } from "../../api/client";
import { useSetDeployStrategy } from "../../api/hooks";
import type { DeployStrategy, DeployStrategyInput, ReleaseStrategy, Service } from "../../api/types";
import { errorText, useToast } from "../../app/toast";
import { Button, Confirm, Input, Select, Switch } from "../ui";
import { FormField } from "../service-editor/parts";

/** The server refuses until this is confirmed: other services use the container name that goes away. */
const NAME_IN_USE = "container_name_in_use";

const TYPES: { id: ReleaseStrategy; label: string; does: string }[] = [
  { id: "rolling", label: "Rolling", does: "Replaces the copies a node at a time. Each new copy is ready before its old one stops." },
  { id: "blue-green", label: "Blue-green", does: "Starts every new copy first, then moves all the traffic at once." },
  { id: "canary", label: "Canary", does: "Sends the new copies 10%, then 50%, then all of the traffic, a minute apart. A YAML document can set other steps." },
  { id: "manual", label: "Manual", does: "Like rolling, but waits for an approval before each node." },
  { id: "recreate", label: "Recreate", does: "Stops the old copies before it starts the new ones, with an interruption. For programs that must be alone with their data." },
];

const TIMINGS = [
  { key: "startup_timeout_secs", label: "Startup timeout (s)", hint: "Longest wait for a new copy to be ready.", min: 1, max: 10_800 },
  { key: "stabilization_secs", label: "Stabilization (s)", hint: "It must stay ready this long before it gets traffic.", min: 0, max: 3600 },
  { key: "drain_secs", label: "Drain timeout (s)", hint: "How long the old copy finishes its requests.", min: 0, max: 3600 },
] as const;

/** The rollout's waits. Only what was changed is sent, so the rest keeps following the last release. */
function Timings({ s, locked, onSave }: { s: DeployStrategy; locked: boolean; onSave: (c: DeployStrategyInput) => void }) {
  const [draft, setDraft] = useState<Partial<Record<(typeof TIMINGS)[number]["key"], string>>>({});
  const changed = TIMINGS.filter((t) => draft[t.key] !== undefined && draft[t.key] !== String(s[t.key]));
  const bad = (t: (typeof TIMINGS)[number]) => {
    const text = draft[t.key];
    return text !== undefined && (!/^\d+$/.test(text) || Number(text) < t.min || Number(text) > t.max);
  };
  return (
    <form
      className="grow"
      onSubmit={(e) => {
        e.preventDefault();
        onSave(Object.fromEntries(changed.map((t) => [t.key, Number(draft[t.key])])));
      }}
    >
      <b>Timings</b>
      <div className="mt-2 grid gap-3 sm:grid-cols-3">
        {TIMINGS.map((t) => (
          <FormField key={t.key} label={t.label} hint={t.hint} error={bad(t) ? `${t.min} to ${t.max} seconds.` : undefined}>
            {(id, invalid) => (
              <Input id={id} type="number" min={t.min} max={t.max} aria-invalid={invalid || undefined} className={`font-mono tabular-nums ${invalid ? "border-bad" : ""}`} disabled={locked} value={draft[t.key] ?? String(s[t.key] ?? "")} onChange={(e) => setDraft((d) => ({ ...d, [t.key]: e.target.value }))} />
            )}
          </FormField>
        ))}
      </div>
      {changed.length > 0 && (
        <div className="mt-3 flex gap-2">
          <Button type="submit" variant="primary" disabled={locked || changed.some(bad)}>
            Save timings
          </Button>
          <Button type="button" variant="ghost" onClick={() => setDraft({})}>
            Discard
          </Button>
        </div>
      )}
    </form>
  );
}

/**
 * Whether Deploy, webhooks and watched tags roll the service out with its
 * release strategy, or replace its copy in place, and which strategy.
 */
export function ServiceStrategy({ a }: { a: Service }) {
  const set = useSetDeployStrategy();
  const toast = useToast();
  const [warning, setWarning] = useState<{ text: string; change: DeployStrategyInput }>();
  const s = a.deploy_strategy;
  if (!s) return null;

  const type = TYPES.find((t) => t.id === s.strategy);
  const locked = set.isPending || a.can_deploy === false;
  const change = (c: DeployStrategyInput, allowNameChange = false) =>
    set.mutate(
      { id: a.id, ...c, allow_name_change: allowNameChange },
      {
        onSuccess: (now) => {
          setWarning(undefined);
          if (c.strategy) toast(now.active ? `Deploys now use ${c.strategy}` : `Set to ${c.strategy}, for when the release strategy is on`);
          else if (c.follow === undefined) toast("Timings saved for the next deploy");
          else toast(c.follow ? "Deploys now use the release strategy" : "Deploys now replace the service in place");
        },
        onError: (e) => {
          if (e instanceof ApiError && e.code === NAME_IN_USE) setWarning({ text: e.message, change: c });
          else toast(errorText(e), "error");
        },
      },
    );

  return (
    <>
      <div className="setrow">
        <div className="grow">
          <b>Use the release strategy</b>
          <p>
            {s.active
              ? "Deploy, webhooks and watched tags start a release. If it can't run, the deploy is refused with the reason."
              : s.mode === "auto"
                ? "Turns on by itself once an endpoint routes to this service. Until then a deploy replaces the running copy in place."
                : "Off: Deploy, webhooks and watched tags replace the running copy in place, with a short interruption."}
          </p>
        </div>
        <Switch checked={s.active} disabled={locked} onChange={(on) => change({ follow: on })} label={<span className="sr-only">Use the release strategy</span>} />
      </div>
      <div className="setrow">
        <div className="grow">
          <b>Strategy</b>
          <p>{type?.does}</p>
          <p>{s.chosen ? "Picked for this service. A YAML document still uses the strategy it names." : "From the last release, or rolling before the first. Pick one to keep it for every deploy."}</p>
        </div>
        <Select aria-label="Strategy" className="w-40" value={s.strategy} disabled={locked} onChange={(e) => change({ strategy: e.target.value as ReleaseStrategy })}>
          {TYPES.map((t) => (
            <option key={t.id} value={t.id}>
              {t.label}
            </option>
          ))}
        </Select>
      </div>
      {s.drain_secs !== undefined && (
        <div className="setrow">
          <Timings s={s} locked={locked} onSave={change} />
        </div>
      )}
      {warning && (
        <Confirm
          open
          onOpenChange={(o) => !o && setWarning(undefined)}
          title="Other services use this container name"
          body={warning.text}
          confirmLabel="Continue anyway"
          busy={set.isPending}
          onConfirm={() => change(warning.change, true)}
        />
      )}
    </>
  );
}
