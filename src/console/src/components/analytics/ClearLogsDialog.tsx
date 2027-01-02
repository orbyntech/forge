import { Loader2 } from "lucide-react";
import { useState } from "react";

import { type AnalyticsStorage, type LogTarget, useClearLogs } from "../../api/analyticsQueries";
import { errorText, useToast } from "../../app/toast";
import { Button, Field, Modal, Select } from "../ui";

const DAY = 86_400_000;

/** Deletes the stored logs of a service, or of all, except the newest days when asked. */
export function ClearLogsDialog({ target, name, dialect, ready, onClose }: { target: LogTarget; name: string; dialect: AnalyticsStorage["dialect"]; ready: boolean; onClose: () => void }) {
  const [keep, setKeep] = useState("0");
  const clear = useClearLogs(dialect);
  const toast = useToast();
  const days = Number(keep);
  const submit = () =>
    clear.mutate(
      { target, before: days ? Date.now() - days * DAY : undefined },
      {
        onSuccess: (n) => {
          toast(`Deleted ${n.toLocaleString()} log ${n === 1 ? "line" : "lines"}`);
          onClose();
        },
      },
    );
  return (
    <Modal open onOpenChange={(o) => !o && !clear.isPending && onClose()} title={`Clear the logs of ${name}?`} description="The stored lines are deleted for good. Services keep running and new lines are stored as before.">
      <form
        className="space-y-4"
        onSubmit={(e) => {
          e.preventDefault();
          submit();
        }}
      >
        <Field label="Delete">
          <Select value={keep} onChange={(e) => setKeep(e.target.value)}>
            <option value="0">All stored lines</option>
            <option value="1">Lines older than 1 day</option>
            <option value="7">Lines older than 7 days</option>
            <option value="30">Lines older than 30 days</option>
          </Select>
        </Field>
        {target.kind === "all" && !days && <p className="text-xs text-warn">This empties the whole log store, including syslog and container output.</p>}
        {clear.isError && (
          <p role="alert" className="text-xs text-bad">
            {errorText(clear.error)}
          </p>
        )}
        <div className="flex justify-end gap-2">
          <Button type="button" onClick={onClose} disabled={clear.isPending}>
            Cancel
          </Button>
          <Button type="submit" variant="danger" disabled={clear.isPending || !ready}>
            {clear.isPending && <Loader2 className="size-4 animate-spin" />}
            Delete logs
          </Button>
        </div>
      </form>
    </Modal>
  );
}
