// Where shells are recorded and for how long (D-337), in one line, with the
// dialog that changes it.
import { Loader2, Settings2 } from "lucide-react";
import { useState } from "react";

import { RECORD_WHERE, type RecordingPolicy, useRecordingPolicy, useSetRecordingPolicy } from "../../api/recordings";
import { errorText, useToast } from "../../app/toast";
import { sentence } from "../../lib/format";
import { useForm } from "../../lib/useForm";
import { Button, Field, Input, Modal, Select, Switch } from "../ui";
import { type PolicyForm, WHERE, policyOf, policyText, spaceText } from "./policy";

/** `noRight`: why the setting cannot be changed. */
export function PolicyStrip({ noRight }: { noRight?: string }) {
  const q = useRecordingPolicy();
  const [open, setOpen] = useState(false);
  if (q.data?.available === false) return null;
  const policy = q.data?.policy;

  return (
    <section className="card" aria-label="Recordings">
      <div className="flex min-h-12 flex-wrap items-center gap-x-3 gap-y-1.5 px-4 py-2 text-sm-dense">
        <span className="min-w-0 flex-1 basis-64 text-muted">
          {policy ? (
            `${policyText(policy)} ${spaceText(policy)}`
          ) : q.isPending ? (
            "Where shells are recorded…"
          ) : (
            <span className="text-bad">{q.error ? `Could not read where shells are recorded: ${errorText(q.error)}` : "This console does not know the server's setting for recordings. Reload the page after an update."}</span>
          )}
        </span>
        <button type="button" className="btn sm ghost" disabled={!policy || !!noRight} title={noRight} onClick={() => setOpen(true)}>
          <Settings2 className="i" />
          Change recording
        </button>
      </div>
      {open && policy && <PolicyDialog policy={policy} onClose={() => setOpen(false)} />}
    </section>
  );
}

function PolicyDialog({ policy, onClose }: { policy: RecordingPolicy; onClose: () => void }) {
  const [form, set] = useForm<PolicyForm>({ record: policy.record, keep: String(policy.keep_days), max: policy.max_gb === null ? null : String(policy.max_gb), required: policy.required });
  const save = useSetRecordingPolicy();
  const toast = useToast();
  const next = policyOf(form);
  const problem = typeof next === "string" ? next : null;

  return (
    <Modal open onOpenChange={(o) => !o && !save.isPending && onClose()} title="Recording of shells" description="Holds for shells that open from now on. Only the limit on space holds at once.">
      <form
        className="space-y-3"
        onSubmit={(e) => {
          e.preventDefault();
          if (typeof next === "string") return;
          save.mutate(next, {
            onSuccess: () => {
              toast("Recording saved");
              onClose();
            },
          });
        }}
      >
        <Field label="Record" hint={WHERE[form.record].help}>
          <Select aria-label="Record" value={form.record} onChange={(e) => set({ record: RECORD_WHERE.find((r) => r === e.target.value) ?? form.record })}>
            {RECORD_WHERE.map((r) => (
              <option key={r} value={r}>
                {WHERE[r].label}
              </option>
            ))}
          </Select>
        </Field>
        <Field label="Days to keep" hint="Then a recording is deleted; 1 to 365.">
          <Input inputMode="numeric" className="block w-24 tabular-nums" value={form.keep} onChange={(e) => set({ keep: e.target.value })} />
        </Field>
        {form.max !== null && (
          <Field label="Space for all recordings, in GiB" hint="When it is used up, the oldest recordings are deleted before their time, and the audit log says so.">
            <Input inputMode="numeric" className="block w-24 tabular-nums" value={form.max} onChange={(e) => set({ max: e.target.value })} />
          </Field>
        )}
        <div>
          <Switch checked={form.required} onChange={(required) => set({ required })} label="No recording, no shell" />
          <p className="text-xs text-faint">
            {form.required
              ? "A shell that cannot be recorded is refused. One that reaches 20 MB, or whose recording fails, is ended."
              : "A shell that cannot be recorded, or that reaches 20 MB, goes on without a recording, and an alarm says so."}
          </p>
        </div>
        <p className="text-xs text-muted">What the screen shows is kept, encrypted on the Forge server; typed keys are not. Each recorded shell says so to the person in it.</p>
        {save.isError && (
          <p role="alert" className="text-xs text-bad">
            {sentence(errorText(save.error))}
          </p>
        )}
        <div className="flex items-center justify-end gap-2">
          <span className="mr-auto text-xs text-muted">{problem}</span>
          <Button variant="ghost" onClick={onClose} disabled={save.isPending}>
            Cancel
          </Button>
          <Button type="submit" variant="primary" disabled={!!problem || save.isPending}>
            {save.isPending && <Loader2 className="size-4 animate-spin" />}
            Save
          </Button>
        </div>
      </form>
    </Modal>
  );
}
