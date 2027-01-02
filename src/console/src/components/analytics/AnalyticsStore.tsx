import { useRef, useState } from "react";

import { type StorageTable, useAnalyticsStorage, useRefreshStorage } from "../../api/analyticsQueries";
import { Confirm } from "../ui";
import { LogServicesPanel } from "./LogServicesPanel";
import { type Draft, isEdited, QueryPanel } from "./QueryPanel";
import { StoragePanel } from "./StoragePanel";

/** `SELECT` of a table's newest rows; the time column differs per table. */
function newest(t: StorageTable): string {
  const time = ["ts", "minute", "hour"].find((c) => t.columns.some((x) => x.name === c));
  return `SELECT *\nFROM ${t.name}${time ? `\nORDER BY ${time} DESC` : ""}\nLIMIT 100`;
}

/** What the analytics store holds and the SQL editor on it: Admins and Platform admins. */
export function AnalyticsStore() {
  const storage = useAnalyticsStorage();
  const refresh = useRefreshStorage();
  const [draft, setDraft] = useState<Draft>({ sql: "", base: "" });
  const [next, setNext] = useState<Draft | null>(null);
  // Counts openings: each one starts the panel anew, without the last result.
  const [opened, setOpened] = useState(0);
  const editor = useRef<HTMLDivElement>(null);

  // Opening something else must not lose edits without a word.
  const show = (d: Draft) => {
    setDraft(d);
    setNext(null);
    setOpened((n) => n + 1);
  };
  const open = (d: Draft) => (isEdited(draft) ? setNext(d) : show(d));

  return (
    <>
      <div className="grid items-start gap-4 xl:grid-cols-2">
        <StoragePanel
          onOpen={(t) => {
            const sql = newest(t);
            open({ sql, base: sql });
            editor.current?.scrollIntoView({ block: "nearest" });
          }}
        />
        <LogServicesPanel storage={storage.data} />
      </div>
      <div ref={editor}>
        <QueryPanel key={opened} draft={draft} storage={storage.data} onDraft={setDraft} onOpen={open} onDeleted={refresh} />
      </div>
      {next && (
        <Confirm
          open
          onOpenChange={(o) => !o && setNext(null)}
          title="Discard the changes in the editor?"
          body="The text in the editor is not saved."
          confirmLabel="Discard"
          cancelLabel="Keep editing"
          onConfirm={() => show(next)}
        />
      )}
    </>
  );
}
