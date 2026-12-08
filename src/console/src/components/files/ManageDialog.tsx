// The explorer's dialogs over several entries: permissions, compress, extract, copy or move, and bulk results.
import type { FileEntry, FileRoot } from "../../api/files";
import type { Manage } from "./explorerActions";
import { BulkDialog, BulkResults, CompressDialog, ExtractDialog, PermissionsDialog } from "./ManageDialogs";
import { Modal } from "../ui";

/** The open multi-entry dialog, if any. */
export function ManageDialog({
  manage,
  serverId,
  root,
  dir,
  windows,
  entries,
  onClose,
  onDone,
}: {
  manage: Manage;
  serverId: string;
  root: FileRoot;
  dir: string;
  windows: boolean;
  entries: FileEntry[];
  onClose: () => void;
  onDone: (msg: string) => void;
}) {
  return (
    <>
        {manage?.kind === "perm" && (
          <PermissionsDialog serverId={serverId} root={root} dir={dir} entries={manage.entries} windows={windows} onClose={onClose} onDone={onDone} />
        )}
        {manage?.kind === "compress" && <CompressDialog serverId={serverId} root={root} dir={dir} entries={manage.entries} windows={windows} existing={entries.map((x) => x.name)} onClose={onClose} onDone={onDone} />}
        {manage?.kind === "extract" && <ExtractDialog serverId={serverId} root={root} path={manage.path} onClose={onClose} onDone={onDone} />}
        {(manage?.kind === "copy" || manage?.kind === "move") && (
          <BulkDialog serverId={serverId} root={root} dir={dir} entries={manage.entries} action={manage.kind} onClose={onClose} onDone={onDone} />
        )}
        {manage?.kind === "results" && (
          <Modal open onOpenChange={(o) => !o && onClose()} title="Results">
            <BulkResults result={manage.result} onClose={onClose} />
          </Modal>
        )}
    </>
  );
}
