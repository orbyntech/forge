import { Loader2 } from "lucide-react";
import { useState } from "react";

import { type FileEntry, type FileRoot, copyEntry, deleteEntry, joinPath, mkdir, moveEntry } from "../../api/files";
import { errorText } from "../../app/toast";
import { Button, Confirm, Field, Input, Modal } from "../ui";

/** The explorer's single-entry dialogs. */
export type Dialog =
  | { kind: "mkdir" | "newfile" }
  | { kind: "rename" | "copy" | "move"; entry: FileEntry }
  | { kind: "delete"; entry: FileEntry; permanent: boolean };

/** New folder / new file / rename / copy / move / delete. */
export function EntryDialog({
  dialog,
  dir,
  serverId,
  root,
  onClose,
  onDone,
}: {
  dialog: Dialog;
  dir: string;
  serverId: string;
  root: FileRoot;
  onClose: () => void;
  onDone: (msg: string, open?: string) => void;
}) {
  const entry = "entry" in dialog ? dialog.entry : undefined;
  const from = entry ? joinPath(dir, entry.name) : "";
  const initial = dialog.kind === "rename" ? entry?.name ?? "" : dialog.kind === "copy" || dialog.kind === "move" ? from : "";
  const [value, setValue] = useState(initial);
  const [overwrite, setOverwrite] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const run = async (f: () => Promise<unknown>, msg: string, open?: string) => {
    setBusy(true);
    setError(null);
    try {
      await f();
      onDone(msg, open);
    } catch (e) {
      setError(errorText(e));
      setBusy(false);
    }
  };

  if (dialog.kind === "delete") {
    return (
      <Confirm
        open
        onOpenChange={(o) => !o && onClose()}
        title={dialog.permanent ? "Delete permanently?" : "Move to trash?"}
        body={
          <>
            <span className="font-mono">{from}</span>{" "}
            {dialog.permanent ? "and everything in it will be removed for good." : "can be restored from the trash."}
            {error && <p className="mt-2 text-bad">{error}</p>}
          </>
        }
        confirmLabel={dialog.permanent ? "Delete" : "Move to trash"}
        busy={busy}
        onConfirm={() => void run(() => deleteEntry(serverId, root.id, from, dialog.permanent), dialog.permanent ? "Deleted" : "Moved to trash")}
      />
    );
  }

  const titles = { mkdir: "New folder", newfile: "New file", rename: "Rename", copy: "Copy to", move: "Move to" } as const;
  const submit = () => {
    const v = value.trim();
    if (!v) return;
    switch (dialog.kind) {
      case "mkdir":
        return void run(() => mkdir(serverId, root.id, joinPath(dir, v)), "Folder created");
      case "newfile":
        // An empty new file opens in the editor; it is created on first save.
        return onDone("Edit the new file and save it", joinPath(dir, v));
      case "rename":
        return void run(() => moveEntry(serverId, root.id, from, joinPath(dir, v), overwrite), "Renamed");
      case "copy":
        return void run(() => copyEntry(serverId, root.id, from, v, overwrite), "Copied");
      case "move":
        return void run(() => moveEntry(serverId, root.id, from, v, overwrite), "Moved");
    }
  };

  return (
    <Modal open onOpenChange={(o) => !o && onClose()} title={titles[dialog.kind]} description={entry ? from : `In ${dir}`}>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          submit();
        }}
      >
        <Field label={dialog.kind === "copy" || dialog.kind === "move" ? "Destination path" : "Name"}>
          <Input autoFocus className="font-mono" value={value} onChange={(e) => setValue(e.target.value)} />
        </Field>
        {(dialog.kind === "rename" || dialog.kind === "copy" || dialog.kind === "move") && (
          <label className="mt-3 flex items-center gap-2 text-xs text-muted">
            <input type="checkbox" checked={overwrite} onChange={(e) => setOverwrite(e.target.checked)} /> Replace the destination if it exists
          </label>
        )}
        {error && <p className="mt-3 text-xs text-bad">{error}</p>}
        <div className="mt-5 flex justify-end gap-2">
          <Button type="button" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" type="submit" disabled={busy || !value.trim() || value === initial}>
            {busy && <Loader2 className="size-4 animate-spin" />} {titles[dialog.kind]}
          </Button>
        </div>
      </form>
    </Modal>
  );
}
