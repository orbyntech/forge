import { PackageOpen } from "lucide-react";
import { useState } from "react";

import { type DataStoreView, useCompactDataStore } from "../../api/datastore";
import { errorText, useToast } from "../../app/toast";
import { bytes, Confirm } from "../ui";

const MIB = 1024 * 1024;

/** Asks before the free room inside a SQLite file goes back to the disk. */
export function CompactButton({ view }: { view: DataStoreView }) {
  const [open, setOpen] = useState(false);
  const compact = useCompactDataStore();
  const toast = useToast();
  const free = view.free_bytes ?? 0;
  const why = !view.can_compact
    ? "Too large to compact while Forge runs: stop Forge and run `forge-server db compact`"
    : free < MIB
      ? "Less than 1 MiB is free inside the file"
      : undefined;
  return (
    <>
      <button type="button" className="btn sm" disabled={!!why} title={why} onClick={() => setOpen(true)}>
        <PackageOpen className="i" />
        Compact…
      </button>
      <Confirm
        open={open}
        onOpenChange={(o) => !compact.isPending && setOpen(o)}
        title="Compact the database?"
        body={`About ${bytes(free)} goes back to the disk. Forge writes the file anew, which takes a few seconds; changes wait until it is done. The disk needs room for two more copies of the data meanwhile.`}
        confirmLabel="Compact"
        confirmVariant="primary"
        busy={compact.isPending}
        onConfirm={() =>
          compact.mutate(undefined, {
            onSuccess: (r) => {
              toast(`Compacted from ${bytes(r.before_bytes)} to ${bytes(r.after_bytes)}`);
              setOpen(false);
            },
            onError: (e) => toast(errorText(e), "error"),
          })
        }
      />
    </>
  );
}
