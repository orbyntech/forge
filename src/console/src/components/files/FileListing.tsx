// The explorer's listing: one row per entry, with selection, context menus and row menus.
import { useQueryClient } from "@tanstack/react-query";
import { File as FileIcon, Folder, Link2, Loader2, Lock } from "lucide-react";
import type { Dispatch, SetStateAction } from "react";

import { type DirPage, type FileEntry, type FileRoot, deleteRoot, joinPath, rootsKey } from "../../api/files";
import { errorText, useToast } from "../../app/toast";
import { mode } from "./explorerFormat";
import { Badge, Button, Confirm, Empty, ErrorNote, RowMenu, Skeleton, Table, Td, bytes, time, type RowAction } from "../ui";

/** The entries of one folder, or its loading, error or empty state. */
export function FileListing({
  loading,
  error,
  entries,
  path,
  open,
  selected,
  checked,
  setChecked,
  windows,
  canWrite,
  go,
  onOpen,
  onPick,
  onRowContext,
  rowActions,
}: {
  loading: boolean;
  error: Error | null;
  entries: FileEntry[];
  path: string;
  open: string | null;
  selected: string | null;
  checked: Set<string>;
  setChecked: Dispatch<SetStateAction<Set<string>>>;
  windows: boolean;
  canWrite: boolean;
  go: (path: string) => void;
  onOpen: (path: string) => void;
  onPick: (ev: React.MouseEvent, name: string) => void;
  onRowContext: (ev: React.MouseEvent | React.KeyboardEvent, e: FileEntry) => void;
  rowActions: (e: FileEntry) => RowAction[];
}) {
  return loading ? (
    <div className="p-3">
      <Skeleton rows={8} />
    </div>
  ) : error ? (
    <div className="p-3">
      <ErrorNote error={error} />
    </div>
  ) : entries.length === 0 ? (
    <Empty icon={<Folder className="size-5" />} title="Empty directory">
      {canWrite ? "Drop files or folders here to upload them." : undefined}
    </Empty>
  ) : (
    <Table
      head={[
        <input
          key="all"
          type="checkbox"
          aria-label="Select all"
          checked={checked.size > 0 && checked.size === entries.filter((x) => !x.protected).length}
          onChange={(ev) => setChecked(ev.target.checked ? new Set(entries.filter((x) => !x.protected).map((x) => x.name)) : new Set())}
        />,
        "Name",
        "Size",
        "Modified",
        windows ? "Attributes" : "Mode",
        windows ? "" : "Owner",
        "",
      ]}
    >
      {entries.map((e) => {
        const p = joinPath(path, e.name);
        const clickable = !e.protected && (e.kind === "dir" || e.kind === "file");
        return (
          <tr
            key={e.name}
            onClick={(ev) => onPick(ev, e.name)}
            onContextMenu={(ev) => onRowContext(ev, e)}
            onKeyDown={(ev) => {
              if (ev.key === "ContextMenu" || (ev.key === "F10" && ev.shiftKey)) onRowContext(ev, e);
            }}
            tabIndex={e.protected ? undefined : 0}
            className={`${open === p || selected === e.name || checked.has(e.name) ? "bg-panel-2" : ""} ${e.protected ? "opacity-60" : ""}`}
            aria-selected={selected === e.name || checked.has(e.name)}
          >
            <Td className="w-6">
              {!e.protected && (
                <input
                  type="checkbox"
                  aria-label={`Select ${e.name}`}
                  checked={checked.has(e.name)}
                  onClick={(ev) => ev.stopPropagation()}
                  onChange={() =>
                    setChecked((c) => {
                      const n = new Set(c);
                      if (n.has(e.name)) n.delete(e.name);
                      else n.add(e.name);
                      return n;
                    })
                  }
                />
              )}
            </Td>
            <Td>
              <button
                className={`flex max-w-[28rem] items-center gap-2 truncate text-left font-mono text-xs ${clickable ? "hover:text-accent" : "cursor-default"}`}
                onDoubleClick={() => clickable && (e.kind === "dir" ? go(p) : onOpen(p))}
                onClick={() => clickable && (e.kind === "dir" ? go(p) : onOpen(p))}
                title={e.protected ? "Protected: Forge does not open this path" : e.link_target ? `${e.name} → ${e.link_target}` : e.name}
              >
                {e.kind === "dir" ? <Folder className="size-4 shrink-0 text-accent" /> : e.kind === "symlink" ? <Link2 className="size-4 shrink-0 text-faint" /> : <FileIcon className="size-4 shrink-0 text-faint" />}
                <span className="truncate">{e.name}</span>
                {e.link_target && <span className="truncate text-faint">→ {e.link_target}</span>}
                {e.protected && <Lock className="size-3 shrink-0 text-warn" aria-label="protected" />}
                {e.mount && <Badge tone="muted">mount</Badge>}
              </button>
            </Td>
            <Td className="font-mono text-xs tabular-nums">{e.kind === "file" ? bytes(e.size) : ""}</Td>
            <Td className="text-xs text-faint">{e.modified_ms ? time(e.modified_ms) : ""}</Td>
            <Td className="font-mono text-xs">{windows ? [e.readonly && "R", e.hidden && "H"].filter(Boolean).join(" ") : mode(e.mode)}</Td>
            <Td className="font-mono text-xs text-faint">{windows ? "" : `${e.owner ?? ""}:${e.group ?? ""}`}</Td>
            <Td className="text-right">{!e.protected && <RowMenu actions={rowActions(e)} label={`Actions for ${e.name}`} />}</Td>
          </tr>
        );
      })}
    </Table>
  );
}

/** How many entries are shown of how many, and Load more. */
export function ListingFooter({ shown, last, hasMore, loadingMore, onMore }: { shown: number; last: DirPage | undefined; hasMore: boolean; loadingMore: boolean; onMore: () => void }) {
  return (
    <div className="flex items-center gap-3 border-t border-line px-3 py-2 text-xs text-faint">
      <span>
        {shown} of {last?.total ?? 0} entries
        {last?.truncated ? " (directory too large, listing truncated)" : ""}
        {last?.skipped_names ? ` · ${last.skipped_names} names are not valid UTF-8 and are not shown` : ""}
      </span>
      {hasMore && (
        <Button variant="ghost" onClick={onMore} disabled={loadingMore}>
          {loadingMore && <Loader2 className="size-4 animate-spin" />} Load more
        </Button>
      )}
    </div>
  );
}

/** Confirms removing a root; the files stay on the node. */
export function RemoveRootConfirm({ serverId, root, onClose, onRemoved }: { serverId: string; root: FileRoot | null; onClose: () => void; onRemoved: () => void }) {
  const qc = useQueryClient();
  const toast = useToast();
  return (
    <Confirm
      open={!!root}
      onOpenChange={(o) => !o && onClose()}
      title={`Remove root ${root?.label ?? ""}?`}
      body={`Users can no longer browse ${root?.base ?? "this directory"} through this root. The files stay on the node.`}
      confirmLabel="Remove root"
      onConfirm={() => {
        const r = root;
        onClose();
        if (!r) return;
        deleteRoot(serverId, r.id).then(
          () => {
            toast("Root removed", "ok");
            onRemoved();
            void qc.invalidateQueries({ queryKey: rootsKey(serverId) });
          },
          (e) => toast(errorText(e), "error"),
        );
      }}
    />
  );
}
