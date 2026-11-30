import { Bookmark, BookmarkPlus, X } from "lucide-react";
import { useState } from "react";

import { type LogFilter, type LogSignal, hasFilter, isSignal, signalFilter, useDeleteLogSignal, useLogSignals, useSaveLogSignal } from "../../api/logs";
import { errorText, useToast } from "../../app/toast";
import { Button, Confirm, Field, Input, Modal } from "../ui";

/** The filter a signal applies on the Logs page. */
const toFilter = (s: LogSignal): LogFilter => ({ ...s.filter });

/**
 * The user's saved log filters ("signals", as in Seq): one click applies a
 * signal, **Save filter** stores the current filter under a name, and the
 * cross on a chip deletes it. Signals are personal.
 */
export function LogSignals({ filter, onApply }: { filter: LogFilter; onApply: (f: LogFilter) => void }) {
  const signals = useLogSignals();
  const remove = useDeleteLogSignal();
  const toast = useToast();
  const [saving, setSaving] = useState(false);
  const [deleting, setDeleting] = useState<LogSignal | null>(null);
  const list = signals.data ?? [];
  const active = list.find((s) => isSignal(filter, s));
  const canSave = hasFilter(filter) && !active;

  return (
    <div className="mb-2 flex flex-wrap items-center gap-1.5 text-xs">
      <span className="inline-flex items-center gap-1 text-faint">
        <Bookmark className="size-3.5" /> Signals
      </span>
      {signals.isError ? (
        <span className="text-bad">Signals could not be loaded: {errorText(signals.error)}</span>
      ) : list.length === 0 && !signals.isPending ? (
        <span className="text-faint">None yet. Filter the logs, then save the filter.</span>
      ) : (
        list.map((s) => {
          const on = s.id === active?.id;
          return (
            <span key={s.id} className={`inline-flex items-center rounded-full border ${on ? "border-accent bg-accent-soft text-accent" : "border-line text-muted hover:border-accent/50"}`}>
              <button
                type="button"
                className="rounded-l-full py-0.5 pr-1 pl-2.5 hover:text-fg focus-visible:outline-2 focus-visible:outline-accent"
                aria-pressed={on}
                title={on ? `${s.name} is applied; select to clear it` : `Apply ${s.name}`}
                onClick={() => onApply(on ? {} : toFilter(s))}
              >
                {s.name}
              </button>
              <button type="button" className="rounded-r-full py-0.5 pr-2 pl-0.5 text-faint hover:text-bad focus-visible:outline-2 focus-visible:outline-accent" aria-label={`Delete signal ${s.name}`} title="Delete signal" onClick={() => setDeleting(s)}>
                <X className="size-3" />
              </button>
            </span>
          );
        })
      )}
      <Button className="ml-auto h-6 px-2 text-xs" variant="ghost" disabled={!canSave} title={active ? `This filter is saved as ${active.name}` : hasFilter(filter) ? "Save the current filter as a signal" : "Filter the logs first"} onClick={() => setSaving(true)}>
        <BookmarkPlus className="size-3.5" /> Save filter
      </Button>
      {saving && <SaveSignal filter={filter} onClose={() => setSaving(false)} />}
      {deleting && (
        <Confirm
          open
          onOpenChange={(o) => !o && setDeleting(null)}
          title={`Delete signal ${deleting.name}?`}
          body="The saved filter is removed. Log events are not affected."
          confirmLabel="Delete"
          busy={remove.isPending}
          onConfirm={() =>
            remove.mutate(deleting.id, {
              onSuccess: () => setDeleting(null),
              onError: (e) => toast(errorText(e), "error"),
            })
          }
        />
      )}
    </div>
  );
}

/** Names the current filter and saves it as a signal. */
function SaveSignal({ filter, onClose }: { filter: LogFilter; onClose: () => void }) {
  const save = useSaveLogSignal();
  const [name, setName] = useState("");
  const parts = Object.entries(signalFilter(filter))
    .filter(([, v]) => v !== undefined)
    .map(([k, v]) => `${k}: ${Array.isArray(v) ? v.join(", ") : String(v)}`);
  const submit = () => save.mutate({ name: name.trim(), filter: signalFilter(filter) }, { onSuccess: onClose });

  return (
    <Modal open onOpenChange={(o) => !o && onClose()} title="Save filter as a signal" description="A signal is a named filter you can apply with one click. Only you see your signals.">
      <form
        className="space-y-3"
        onSubmit={(e) => {
          e.preventDefault();
          submit();
        }}
      >
        <Field label="Name" hint="1 to 60 characters, unique among your signals.">
          <Input autoFocus value={name} maxLength={60} onChange={(e) => setName(e.target.value)} placeholder="Rotation worker errors" />
        </Field>
        <ul className="space-y-0.5 rounded-md border border-line bg-panel-2/50 p-2 font-mono text-[11px] text-muted">
          {parts.map((p) => (
            <li key={p} className="break-all">
              {p}
            </li>
          ))}
        </ul>
        {save.isError && <p className="text-xs text-bad">{errorText(save.error)}</p>}
        <div className="flex justify-end gap-2">
          <Button type="button" variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button type="submit" variant="primary" disabled={!name.trim() || save.isPending}>
            Save signal
          </Button>
        </div>
      </form>
    </Modal>
  );
}
