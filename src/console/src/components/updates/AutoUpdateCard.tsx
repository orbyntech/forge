import { useState } from "react";

import { DAYS, useAutoUpdate, useSaveAutoUpdate, type AutoUpdate } from "../../api/agentUpdates";
import { useMe } from "../../api/hooks";
import { useToast } from "../../app/toast";
import { Input, Skeleton, Switch, UnsavedBar, ago, short, time } from "../ui";
import { Card, Hint, Pill } from "../ui/forge";
import { Problem } from "./Problem";
import { clampBatch } from "./batch";

// Automatic updates are fleet-wide: `system.update` on the platform (platform admins).
const MANAGERS = ["platform_admin"];
const DAY_LABEL: Record<string, string> = { mon: "Mon", tue: "Tue", wed: "Wed", thu: "Thu", fri: "Fri", sat: "Sat", sun: "Sun" };

const timeOk = (t: string) => /^([01]\d|2[0-3]):[0-5]\d$/.test(t);
/** `2:00` and `0200` mean 02:00; anything else stays as typed. */
const tidyTime = (t: string) => {
  const m = /^(\d{1,2}):?(\d{2})$/.exec(t.trim());
  return m ? `${(m[1] ?? "").padStart(2, "0")}:${m[2]}` : t.trim();
};

function problemOf(a: AutoUpdate): string | null {
  if (!timeOk(a.start) || !timeOk(a.end)) return "Times are 24-hour, such as 02:00";
  return a.start === a.end ? "Start and end must differ" : null;
}

/** Automatic agent updates: on or off, and the weekly window they run in. */
export function AutoUpdateCard({ onJob }: { onJob: (id: string) => void }) {
  const toast = useToast();
  const q = useAutoUpdate();
  const bindings = useMe().data?.bindings;
  const canEdit = (Array.isArray(bindings) ? bindings : []).some((b) => MANAGERS.includes(b?.role));
  const [draft, setDraft] = useState<AutoUpdate>();
  const [batchText, setBatchText] = useState<string>();
  const server = q.data ?? undefined;
  const form = draft ?? server;

  const save = useSaveAutoUpdate({
    onSuccess: (a) => {
      setDraft(undefined);
      setBatchText(undefined);
      toast(a.enabled ? "Automatic agent updates are on" : "Automatic agent updates are off");
    },
  });

  if (q.data === null) return null; // Older server: no automatic updates.

  const set = (p: Partial<AutoUpdate>) => form && setDraft({ ...form, ...p });
  const toggleDay = (d: string) => form && set({ days: form.days.includes(d) ? form.days.filter((x) => x !== d) : DAYS.filter((x) => x === d || form.days.includes(x)) });
  const dirty = !!draft && !!server && JSON.stringify(draft) !== JSON.stringify(server);
  const invalid = form ? problemOf(form) : null;
  const ro = !canEdit || save.isPending;

  return (
    <Card
      title="Automatic updates"
      sub="Starts one rollout per new version, inside this window."
      aside={server && <Pill tone={server.enabled ? "ok" : ""}>{server.enabled ? "On" : "Off"}</Pill>}
    >
      {q.isLoading ? (
        <Skeleton rows={2} />
      ) : q.isError || !form ? (
        <Problem error={q.error ?? new Error("Automatic update settings are unavailable.")} />
      ) : (
        <div className="space-y-4">
          <Switch checked={form.enabled} onChange={(v) => set({ enabled: v })} label="Update agents automatically" disabled={ro} title={canEdit ? undefined : "Only platform admins change this"} />

          <div className="upd-window">
            <div>
              <div className="lb">Days</div>
              <div className="upd-days" role="group" aria-label="Days">
                {DAYS.map((d) => (
                  <button key={d} type="button" aria-pressed={form.days.includes(d)} disabled={ro} onClick={() => toggleDay(d)}>
                    {DAY_LABEL[d]}
                  </button>
                ))}
              </div>
            </div>
            <div>
              <div className="lb">
                Window <span className="faint">(24-hour, UTC)</span>
              </div>
              <div className="flex items-center gap-2">
                <TimeInput label="Start" value={form.start} disabled={ro} onChange={(start) => set({ start })} />
                <span className="sm muted">to</span>
                <TimeInput label="End" value={form.end} disabled={ro} onChange={(end) => set({ end })} />
              </div>
            </div>
            <label>
              <span className="lb block">Nodes at a time</span>
              <Input
                type="number"
                min={1}
                max={100}
                className="w-24 tabular-nums"
                value={batchText ?? String(form.batch)}
                disabled={ro}
                onChange={(e) => {
                  setBatchText(e.target.value);
                  set({ batch: clampBatch(Number(e.target.value)) });
                }}
                onBlur={() => setBatchText(undefined)}
              />
            </label>
          </div>

          <p className={`sm ${invalid ? "text-bad" : "muted"}`} role={invalid ? "alert" : undefined}>
            {invalid ?? summary(form)}
          </p>

          {canEdit ? (
            <UnsavedBar
              dirty={dirty}
              summary={invalid ?? undefined}
              saveDisabled={!!invalid}
              saving={save.isPending}
              onSave={() => draft && save.mutate(draft)}
              onDiscard={() => {
                setDraft(undefined);
                setBatchText(undefined);
                save.reset();
              }}
            />
          ) : (
            <p className="sm faint">Only platform admins change automatic updates.</p>
          )}
          <Problem error={save.error} />
          {server && <History setting={server} onJob={onJob} onRenew={canEdit && !dirty ? () => save.mutate(server) : undefined} renewing={save.isPending} />}
        </div>
      )}
    </Card>
  );
}

function summary(a: AutoUpdate): string {
  const days = a.days.length === 0 || a.days.length === DAYS.length ? "Every day" : a.days.map((d) => DAY_LABEL[d]).join(", ");
  const night = a.start > a.end ? " the next day" : "";
  return `${days}, from ${a.start} to ${a.end}${night} UTC, ${a.batch === 1 ? "one node" : `${a.batch} nodes`} at a time. A failed node stops the rollout.`;
}

function TimeInput({ label, value, disabled, onChange }: { label: string; value: string; disabled: boolean; onChange: (v: string) => void }) {
  return (
    <Input
      className="w-20 text-center font-mono tabular-nums"
      aria-label={`${label}, 24-hour UTC`}
      aria-invalid={!timeOk(value)}
      inputMode="numeric"
      maxLength={5}
      placeholder="02:00"
      value={value}
      disabled={disabled}
      onChange={(e) => onChange(e.target.value)}
      onBlur={(e) => tidyTime(e.target.value) !== value && onChange(tidyTime(e.target.value))}
    />
  );
}

/** Who the rollouts run as, until when, and how the last one went. */
function History({ setting: a, onJob, onRenew, renewing }: { setting: AutoUpdate; onJob: (id: string) => void; onRenew?: () => void; renewing: boolean }) {
  if (!a.enabled_by && !a.last_target && !a.last_error) return null;

  return (
    <div className="space-y-3 border-t border-line pt-3">
      <dl className="flex flex-wrap gap-x-6 gap-y-1 text-xs text-muted">
        {a.enabled_by && (
          <div className="flex gap-1.5">
            <dt>Runs as</dt>
            <dd className="mono text-fg">{a.enabled_by}</dd>
          </div>
        )}
        {a.enabled && a.expires_at !== null && (
          <div className="flex gap-1.5" title="Rollouts rely on the sign-in that saved this setting, for 90 days. Renewing saves it again as you.">
            <dt>Runs until</dt>
            <dd className="text-fg">{time(a.expires_at)}</dd>
            {onRenew && (
              <dd>
                <button type="button" className="text-accent hover:underline disabled:opacity-60" disabled={renewing} onClick={onRenew}>
                  Renew
                </button>
              </dd>
            )}
          </div>
        )}
        {a.last_target && (
          <div className="flex gap-1.5">
            <dt>Last version</dt>
            <dd className="mono text-fg">{a.last_target}</dd>
            {a.last_job && (
              <dd>
                <button type="button" className="text-accent hover:underline" onClick={() => onJob(a.last_job!)}>
                  job {short(a.last_job)}
                </button>
              </dd>
            )}
          </div>
        )}
        {a.enabled_at !== null && (
          <div className="flex gap-1.5" title={time(a.enabled_at)}>
            <dt>Saved</dt>
            <dd className="text-fg">{ago(a.enabled_at)}</dd>
          </div>
        )}
      </dl>
      {a.last_error && <Hint tone="warn">Last automatic rollout: {a.last_error}</Hint>}
    </div>
  );
}
