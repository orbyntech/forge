import { Loader2 } from "lucide-react";
import { useState } from "react";

import { type StoreHistory, useClearHistory, useHistoryCount } from "../../api/datastore";
import { errorText, useToast } from "../../app/toast";
import { Button, Field, Modal, Select } from "../ui";
import { ages, AREAS, CLEARING, daysText } from "./areas";

/** Deletes finished history of one kind from an age on, after saying how much that is. */
export function ClearHistoryDialog({ what, minDays, sqlite, onClose }: { what: StoreHistory; minDays: number; sqlite: boolean; onClose: () => void }) {
  const { options, start } = ages(minDays);
  const [days, setDays] = useState(start);
  const count = useHistoryCount(what, days);
  const clear = useClearHistory();
  const toast = useToast();
  const { noun, stays } = CLEARING[what];
  const n = count.data?.entries;
  const submit = () =>
    clear.mutate(
      { what, days },
      {
        onSuccess: (r) => {
          toast(`Deleted ${r.removed.toLocaleString()} ${noun}${r.more ? "; more are left, so clear again" : ""}`);
          onClose();
        },
      },
    );
  return (
    <Modal open onOpenChange={(o) => !o && !clear.isPending && onClose()} title={`Clear ${AREAS[what].label.toLowerCase()}?`} description={stays}>
      <form
        className="space-y-4"
        onSubmit={(e) => {
          e.preventDefault();
          submit();
        }}
      >
        <Field label="Delete what is older than">
          <Select value={days} onChange={(e) => setDays(Number(e.target.value))}>
            {options.map((d) => (
              <option key={d} value={d}>
                {daysText(d)}
              </option>
            ))}
          </Select>
        </Field>
        <p className="text-sm-dense" aria-live="polite">
          {count.isError ? (
            <span className="text-bad">{errorText(count.error)}</span>
          ) : n === undefined ? (
            <span className="text-muted">Counting…</span>
          ) : n === 0 ? (
            <span className="text-muted">Nothing is that old.</span>
          ) : (
            <>
              <b>{n.toLocaleString()}</b> {noun} will be deleted for good.
              {sqlite && <span className="text-muted"> The file keeps its size: new data fills the room first.</span>}
            </>
          )}
        </p>
        {clear.isError && (
          <p role="alert" className="text-xs text-bad">
            {errorText(clear.error)}
          </p>
        )}
        <div className="flex justify-end gap-2">
          <Button type="button" onClick={onClose} disabled={clear.isPending}>
            Cancel
          </Button>
          <Button type="submit" variant="danger" disabled={clear.isPending || !n}>
            {clear.isPending && <Loader2 className="size-4 animate-spin" />}
            Delete
          </Button>
        </div>
      </form>
    </Modal>
  );
}
