// Menus of the file explorer: a row's actions, the multi-selection's and the folder's.
import type { Dispatch, RefObject, SetStateAction } from "react";
import { Copy, CopyPlus, Download, Eye, EyeOff, FileArchive, FilePlus, Fingerprint, Folder, FolderInput, FolderPlus, FolderUp, Pencil, RefreshCw, ShieldCheck, Trash2, Upload } from "lucide-react";

import { type BulkResult, type FileEntry, type FileRoot, downloadUrl, hashFile, isArchive, joinPath } from "../../api/files";
import { errorText, type useToast } from "../../app/toast";
import { COPY_BLOCKED, copyText } from "../../lib/clipboard";
import type { Dialog } from "./EntryDialog";
import type { RowAction } from "../ui";

/** A dialog over several entries, an archive or a bulk result. */
export type Manage =
  | { kind: "perm" | "compress" | "copy" | "move"; entries: FileEntry[] }
  | { kind: "extract"; path: string }
  | { kind: "results"; result: BulkResult }
  | null;

/** What the explorer's menus read and change. */
export interface ExplorerActionContext {
  serverId: string;
  root: FileRoot;
  path: string;
  windows: boolean;
  hidden: boolean;
  canWrite: boolean;
  canDelete: boolean;
  go: (path: string) => void;
  setOpen: (path: string) => void;
  setDialog: (dialog: Dialog) => void;
  setManage: (manage: Manage) => void;
  setPurging: (count: number) => void;
  setUploadOpen: (open: boolean) => void;
  setHidden: Dispatch<SetStateAction<boolean>>;
  dirRef: RefObject<HTMLInputElement | null>;
  refresh: () => void;
  toast: ReturnType<typeof useToast>;
  downloadChosen: () => Promise<void>;
  bulkDelete: (permanent: boolean) => Promise<void>;
}

/** One entry's menu. */
export function rowActions(c: ExplorerActionContext, e: FileEntry): RowAction[] {
  const { serverId, root, path, windows, canWrite, canDelete, go, setOpen, setDialog, setManage, toast } = c;
  const p = joinPath(path, e.name);
  return [
    { label: "Open", icon: e.kind === "dir" ? Folder : Eye, onSelect: () => (e.kind === "dir" ? go(p) : setOpen(p)), hidden: e.kind === "symlink" || e.kind === "other" },
    { label: "Download", icon: Download, onSelect: () => window.open(downloadUrl(serverId, root.id, p), "_self"), hidden: e.kind !== "file" },
    { label: "Rename (F2)", icon: Pencil, onSelect: () => setDialog({ kind: "rename", entry: e }), hidden: !canWrite || !canDelete },
    { label: "Copy to…", icon: CopyPlus, onSelect: () => setDialog({ kind: "copy", entry: e }), hidden: !canWrite },
    { label: "Move to…", icon: FolderInput, onSelect: () => setDialog({ kind: "move", entry: e }), hidden: !canWrite || !canDelete },
    {
      label: "SHA-256",
      icon: Fingerprint,
      hidden: e.kind !== "file",
      onSelect: () =>
        void hashFile(serverId, root.id, p)
          .then((h) => {
            void copyText(h.sha256).then((ok) => (ok ? toast(`SHA-256 copied: ${h.sha256.slice(0, 16)}…`, "ok") : toast(COPY_BLOCKED, "error")));
          })
          .catch((err) => toast(errorText(err), "error")),
    },
    { label: "Copy path", icon: Copy, onSelect: () => void copyText(p).then((ok) => (ok ? toast("Path copied") : toast(COPY_BLOCKED, "error"))) },
    { label: "Compress…", icon: FileArchive, onSelect: () => setManage({ kind: "compress", entries: [e] }), hidden: !canWrite },
    { label: "Extract…", icon: FolderInput, onSelect: () => setManage({ kind: "extract", path: p }), hidden: !canWrite || e.kind !== "file" || !isArchive(e.name) },
    { label: "Permissions…", icon: ShieldCheck, onSelect: () => setManage({ kind: "perm", entries: [e] }), hidden: !root.permissions.admin && !windows },
    { label: "Move to trash", icon: Trash2, danger: true, onSelect: () => setDialog({ kind: "delete", entry: e, permanent: false }), hidden: !canDelete || root.kind === "container" },
    { label: "Delete permanently", icon: Trash2, danger: true, onSelect: () => setDialog({ kind: "delete", entry: e, permanent: true }), hidden: !canDelete },
  ];
}

/** Actions on the whole multi-selection: the selection bar and its right-click menu. */
export function bulkActions(c: ExplorerActionContext, sel: FileEntry[]): RowAction[] {
  const { root, windows, canWrite, canDelete, setManage, setPurging, downloadChosen, bulkDelete } = c;
  return [
    { label: "Download", icon: Download, onSelect: () => void downloadChosen() },
    { label: "Copy to…", icon: CopyPlus, onSelect: () => setManage({ kind: "copy", entries: sel }), hidden: !canWrite },
    { label: "Move to…", icon: FolderInput, onSelect: () => setManage({ kind: "move", entries: sel }), hidden: !canWrite || !canDelete },
    { label: "Compress…", icon: FileArchive, onSelect: () => setManage({ kind: "compress", entries: sel }), hidden: !canWrite },
    { label: "Permissions…", icon: ShieldCheck, onSelect: () => setManage({ kind: "perm", entries: sel }), hidden: !root.permissions.admin || windows },
    { label: "Move to trash", icon: Trash2, danger: true, onSelect: () => void bulkDelete(false), hidden: !canDelete || root.kind === "container" },
    {
      label: "Delete permanently",
      icon: Trash2,
      danger: true,
      onSelect: () => setPurging(sel.length),
      hidden: !canDelete,
    },
  ];
}

/** Folder-level actions for a right-click on empty space in the listing. */
export function folderActions(c: ExplorerActionContext): RowAction[] {
  const { path, hidden, canWrite, setDialog, setUploadOpen, setHidden, dirRef, refresh, toast } = c;
  return [
    { label: "New folder", icon: FolderPlus, onSelect: () => setDialog({ kind: "mkdir" }), hidden: !canWrite },
    { label: "New file", icon: FilePlus, onSelect: () => setDialog({ kind: "newfile" }), hidden: !canWrite },
    { label: "Upload files…", icon: Upload, onSelect: () => setUploadOpen(true), hidden: !canWrite },
    { label: "Upload folder…", icon: FolderUp, onSelect: () => dirRef.current?.click(), hidden: !canWrite },
    { label: "Copy path", icon: Copy, onSelect: () => void copyText(path).then((ok) => (ok ? toast("Path copied") : toast(COPY_BLOCKED, "error"))) },
    { label: hidden ? "Hide hidden files" : "Show hidden files", icon: hidden ? EyeOff : Eye, onSelect: () => setHidden((h) => !h) },
    { label: "Refresh", icon: RefreshCw, onSelect: refresh },
  ];
}
