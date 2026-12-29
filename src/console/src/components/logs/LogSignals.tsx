import { Bookmark, BookmarkPlus } from "lucide-react";
import { useState } from "react";

import { type LogFilter, type LogSignal, hasFilter, isSignal, narrowed, signalFilter, useDeleteLogSignal, useLogSignals, useSaveLogSignal, useUpdateLogSignal } from "../../api/logs";
import { errorText, useToast } from "../../app/toast";
import { Button, Confirm, Field, Input, Modal, RowMenu } from "../ui";

/** The filter a signal applies on the Logs page. */
const toFilter = (s: LogSignal): LogFilter => ({ ...s.filter });

/**
 * The user's saved log filters ("signals", as in Seq): one click applies a
 * signal, its menu adds it to the current filter, saves the current filter
 * in it, renames or deletes it. **Save filter** stores the current filter
 * under a new name. Signals are personal and keep no time range.
 */
export function LogSignals({ filter, onApply }: { filter: LogFilter; onApply: (f: LogFilter) => void }) {
  const signals = useLogSignals();
  const remove = useDeleteLogSignal();
  const update = useUpdateLogSignal();
  const toast = useToast();
  const [saving, setSaving] = useState(false);
  const [deleting, setDeleting] = useState<LogSignal | null>(null);
  const [renaming, setRenaming] = useState<LogSignal | null>(null);
  const list = signals.data ?? [];
  const active = list.find((s) => isSignal(filter, s));
  const canSave = hasFilter(filter) && !active;

  return (
    <div className="seq-sig">
      <span className="inline-flex items-center gap-1 text-faint" title="Your saved filters">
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
            <span key={s.id} className={`sig ${on ? "on" : ""}`}>
              <button
                type="button"
                className="sig-b"
                aria-pressed={on}
                title={on ? `${s.name} is applied; select to clear it` : `Apply ${s.name}`}
                onClick={() => onApply(on ? {} : toFilter(s))}
              >
                {s.name}
              </button>
              <span className="sig-m">
              <RowMenu
                label={`Actions for signal ${s.name}`}
                actions={[
                  { label: "Add to the current filter", disabled: on, onSelect: () => onApply(narrowed(filter, s.filter)) },
                  {
                    label: "Save the current filter here",
                    disabled: on || !hasFilter(filter),
                    onSelect: () =>
                      update.mutate(
                        { id: s.id, name: s.name, filter: signalFilter(filter) },
                        { onSuccess: () => toast(`${s.name} now holds the current filter`), onError: (e) => toast(errorText(e), "error") },
                      ),
                  },
                  { label: "Rename…", onSelect: () => setRenaming(s) },
                  { label: "Delete…", danger: true, onSelect: () => setDeleting(s) },
                ]}
              />
              </span>
            </span>
          );
        })
      )}
      <button type="button" className="sig-save" disabled={!canSave} title={active ? `This filter is saved as ${active.name}` : hasFilter(filter) ? "Save the current filter as a signal" : "Filter the logs first"} onClick={() => setSaving(true)}>
        <BookmarkPlus className="size-3.5" /> Save filter
      </button>
      {saving && <SaveSignal filter={filter} onClose={() => setSaving(false)} />}
      {renaming && <SaveSignal signal={renaming} filter={renaming.filter} onClose={() => setRenaming(null)} />}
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

/** Names a filter and saves it as a signal, or renames `signal`. */
function SaveSignal({ filter, signal, onClose }: { filter: LogFilter; signal?: LogSignal; onClose: () => void }) {
  const create = useSaveLogSignal();
  const update = useUpdateLogSignal();
  const save = signal ? update : create;
  const [name, setName] = useState(signal?.name ?? "");
  const parts = Object.entries(signalFilter(filter))
    .filter(([, v]) => v !== undefined)
    .map(([k, v]) => `${k}: ${Array.isArray(v) ? v.join(", ") : String(v)}`);
  const submit = () => {
    const body = { name: name.trim(), filter: signalFilter(filter) };
    if (signal) update.mutate({ ...body, id: signal.id }, { onSuccess: onClose });
    else create.mutate(body, { onSuccess: onClose });
  };

  return (
    <Modal open onOpenChange={(o) => !o && onClose()} title={signal ? "Rename signal" : "Save filter as a signal"} description="A signal is a named filter you can apply with one click, in any time range. Only you see your signals.">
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
        <ul className="space-y-0.5 rounded-md border border-line bg-panel-2/50 p-2 font-mono text-2xs text-muted">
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
            {signal ? "Rename" : "Save signal"}
          </Button>
        </div>
      </form>
    </Modal>
  );
}
