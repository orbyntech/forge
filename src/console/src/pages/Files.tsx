import { useQueryClient } from "@tanstack/react-query";
import { useMemo, useRef, useState } from "react";

import {
  type FileEntry,
  type FileRoot,
  downloadUrl,
  fileKeys,
  joinPath,
  mkdir,
  parentPath,
  rootsKey,
  archiveUrl,
  bulk,
  useDirectory,
  useFileRoots,
  uniqueRoots,
} from "../api/files";
import { errorText, useToast } from "../app/toast";
import { FileViewer } from "../components/files/FileViewer";
import { AccessPanel } from "../components/files/AccessPanel";
import { RootsDialog, SearchDrawer, TrashDrawer } from "../components/files/FilePanels";
import { UploadDialog, filesFromDrop, useUploadQueue } from "../components/files/UploadDialog";
import { EntryDialog, type Dialog } from "../components/files/EntryDialog";
import { type ExplorerPanel, PathBar, RootBar, SelectionBar } from "../components/files/ExplorerBars";
import { FileListing, ListingFooter, RemoveRootConfirm } from "../components/files/FileListing";
import { useExplorerKeys, useFileSelection } from "../components/files/useFileSelection";
import { ManageDialog } from "../components/files/ManageDialog";
import { type ExplorerActionContext, type Manage, bulkActions, folderActions, rowActions } from "../components/files/explorerActions";
import { Confirm, Empty, ErrorNote, PointerMenu, type PointerMenuState, menuPoint, Skeleton } from "../components/ui";


/** File explorer for one node: roots, browse, view, edit, upload and manage files. */
export function FileExplorer({ serverId, disabled, initialRoot }: { serverId: string; disabled?: boolean; initialRoot?: string }) {
  const roots = useFileRoots(serverId);
  const [rootId, setRootId] = useState<string | null>(initialRoot ?? null);
  // Unique by id: a duplicated root from the server never breaks the list.
  const rootList = useMemo(() => uniqueRoots(roots.data?.roots), [roots.data]);
  const root: FileRoot | undefined = rootList.find((r) => r.id === rootId) ?? rootList[0];
  const [removingRoot, setRemovingRoot] = useState<FileRoot | null>(null);
  // Items awaiting confirmation of a permanent delete.
  const [purging, setPurging] = useState<number | null>(null);
  const [path, setPath] = useState("/");
  const [draft, setDraft] = useState("/");
  const [hidden, setHidden] = useState(false);
  const [open, setOpen] = useState<string | null>(null);
  const [manage, setManage] = useState<Manage>(null);
  const [dialog, setDialog] = useState<Dialog | null>(null);
  const [menu, setMenu] = useState<PointerMenuState | null>(null);
  const [panel, setPanel] = useState<ExplorerPanel | null>(null);
  const [uploadOpen, setUploadOpen] = useState(false);
  const [dragging, setDragging] = useState(false);
  const dirRef = useRef<HTMLInputElement>(null);
  const qc = useQueryClient();
  const toast = useToast();
  const queue = useUploadQueue(serverId, () => void qc.invalidateQueries({ queryKey: fileKeys.node(serverId) }));

  // Another root starts at its top; a new path replaces the address bar text.
  const [shownRoot, setShownRoot] = useState(root?.id);
  if (shownRoot !== root?.id) {
    setShownRoot(root?.id);
    setPath("/");
    setOpen(null);
  }
  const [shownPath, setShownPath] = useState(path);
  if (shownPath !== path) {
    setShownPath(path);
    setDraft(path);
  }
  const dir = useDirectory(serverId, root?.id ?? "node", path, hidden, !!root);

  const pages = useMemo(() => dir.data?.pages ?? [], [dir.data]);
  const entries = useMemo(() => pages.flatMap((p) => p.entries), [pages]);
  const { selected, setSelected, checked, setChecked, anchor, pick } = useFileSelection(entries);
  const last = pages[pages.length - 1];
  const windows = roots.data?.os === "windows";
  const canWrite = !!root && !root.read_only && root.permissions.write;
  const canDelete = !!root && !root.read_only && root.permissions.delete;
  const refresh = () => void qc.invalidateQueries({ queryKey: fileKeys.node(serverId) });

  const go = (p: string) => {
    setPath(p || "/");
    setOpen(null);
    setSelected(null);
    setChecked(new Set());
  };


  useExplorerKeys({ selected, dialog, panel, entries, canWrite, canDelete, setDialog, setChecked });

  if (disabled) return <Empty title="Files are unavailable">This node is revoked.</Empty>;
  if (roots.isLoading) return <Skeleton rows={6} />;
  if (roots.error) return <ErrorNote error={roots.error} />;
  if (!root) {
    return (
      <Empty title="No file roots">
        You can't open any directory on this node. An administrator can approve service directories for you.
      </Empty>
    );
  }

  /** Uploads files, creating folders for their relative paths first. */
  const upload = async (items: { file: File; rel: string }[]) => {
    if (!canWrite || !items.length) return;
    setUploadOpen(true);
    const dirs = new Set<string>();
    for (const { rel } of items) {
      const parts = rel.split("/").slice(0, -1);
      for (let i = 1; i <= parts.length; i++) dirs.add(parts.slice(0, i).join("/"));
    }
    for (const d of [...dirs].sort((a, b) => a.length - b.length)) {
      await mkdir(serverId, root.id, joinPath(path, d)).catch(() => undefined);
    }
    queue.add(items.map(({ file, rel }) => ({ file, name: rel, root: root.id, dest: joinPath(path, rel) })));
  };

  const onDrop = async (ev: React.DragEvent) => {
    ev.preventDefault();
    setDragging(false);
    if (!canWrite) return;
    void upload(await filesFromDrop(ev.dataTransfer));
  };


  const chosen = entries.filter((x) => checked.has(x.name));
  const done = (msg: string) => {
    setManage(null);
    setChecked(new Set());
    refresh();
    toast(msg, "ok");
  };
  const downloadChosen = async () => {
    try {
      const one = chosen.length === 1 ? chosen[0] : undefined;
      const url =
        one && one.kind === "file"
          ? downloadUrl(serverId, root.id, joinPath(path, one.name))
          : await archiveUrl(serverId, root.id, chosen.map((x) => joinPath(path, x.name)));
      window.open(url, "_self");
    } catch (err) {
      toast(errorText(err), "error");
    }
  };
  /** Right-click on a row: select it first unless it is part of a multi-selection. */
  const rowContext = (ev: React.MouseEvent | React.KeyboardEvent, e: FileEntry) => {
    ev.preventDefault();
    ev.stopPropagation();
    if (e.protected) return;
    const at = menuPoint(ev as React.MouseEvent<Element>);
    if (checked.size > 1 && checked.has(e.name)) {
      setMenu({ ...at, actions: bulkActions(ctx, chosen), label: `Actions for ${chosen.length} items` });
      return;
    }
    setChecked(new Set());
    anchor.current = e.name;
    setSelected(e.name);
    setMenu({ ...at, actions: rowActions(ctx, e), label: `Actions for ${e.name}` });
  };
  const bulkDelete = async (permanent: boolean) => {
    try {
      const r = await bulk(serverId, root.id, permanent ? "delete" : "trash", chosen.map((x) => joinPath(path, x.name)));
      setChecked(new Set());
      refresh();
      if (r.failed) setManage({ kind: "results", result: r });
      else toast(permanent ? `Deleted ${r.ok} item(s)` : `Moved ${r.ok} item(s) to the trash`, "ok");
    } catch (err) {
      toast(errorText(err), "error");
    }
  };

  const ctx: ExplorerActionContext = {
    serverId,
    root,
    path,
    windows,
    hidden,
    canWrite,
    canDelete,
    go,
    setOpen,
    setDialog,
    setManage,
    setPurging,
    setUploadOpen,
    setHidden,
    dirRef,
    refresh,
    toast,
    downloadChosen,
    bulkDelete,
  };

  return (
    <div className="min-w-0 rounded-lg border border-line bg-panel">
      <RootBar root={root} rootList={rootList} canWrite={canWrite} mfa={roots.data?.mfa} onRoot={setRootId} onRemoveRoot={setRemovingRoot} onPanel={setPanel} />

      <PathBar
        root={root}
        windows={windows}
        path={path}
        draft={draft}
        onDraft={setDraft}
        go={go}
        hidden={hidden}
        onToggleHidden={() => setHidden((h) => !h)}
        onRefresh={refresh}
        fetching={dir.isFetching}
        canWrite={canWrite}
        onDialog={setDialog}
        dirRef={dirRef}
        onUpload={upload}
        queue={queue}
        onUploadOpen={() => setUploadOpen(true)}
      />

      {chosen.length > 0 && <SelectionBar chosen={chosen} actions={bulkActions(ctx, chosen)} onClear={() => setChecked(new Set())} />}

      <div className={`grid min-w-0 ${open ? "lg:grid-cols-2" : ""}`}>
        <div
          className={`min-w-0 overflow-x-auto ${dragging ? "outline-2 -outline-offset-2 outline-dashed outline-accent" : ""}`}
          onDragOver={(e) => {
            if (!canWrite) return;
            e.preventDefault();
            setDragging(true);
          }}
          onDragLeave={() => setDragging(false)}
          onDrop={(e) => void onDrop(e)}
          onContextMenu={(ev) => {
            // Leave the native menu in text fields; everywhere else show the folder menu.
            if ((ev.target as HTMLElement)?.closest("input,textarea,.monaco-editor")) return;
            ev.preventDefault();
            setMenu({ ...menuPoint(ev), actions: folderActions(ctx), label: `Actions for ${path}` });
          }}
        >
          <FileListing
            loading={dir.isLoading}
            error={dir.error}
            entries={entries}
            path={path}
            open={open}
            selected={selected}
            checked={checked}
            setChecked={setChecked}
            windows={windows}
            canWrite={canWrite}
            go={go}
            onOpen={setOpen}
            onPick={pick}
            onRowContext={rowContext}
            rowActions={(e) => rowActions(ctx, e)}
          />
          <ListingFooter shown={entries.length} last={last} hasMore={dir.hasNextPage} loadingMore={dir.isFetchingNextPage} onMore={() => void dir.fetchNextPage()} />
        </div>
        {open && <FileViewer key={open} serverId={serverId} root={root} path={open} onClose={() => setOpen(null)} onSaved={refresh} />}
      </div>

      <UploadDialog open={uploadOpen} onOpenChange={setUploadOpen} dir={path} queue={queue} onFiles={(items) => void upload(items)} onFolder={() => dirRef.current?.click()} />
      <PointerMenu menu={menu} onClose={() => setMenu(null)} />
      <ManageDialog manage={manage} serverId={serverId} root={root} dir={path} windows={windows} entries={entries} onClose={() => setManage(null)} onDone={done} />
      {dialog && (
        <EntryDialog
          dialog={dialog}
          dir={path}
          onClose={() => setDialog(null)}
          onDone={(msg, newOpen) => {
            setDialog(null);
            refresh();
            toast(msg, "ok");
            if (newOpen) setOpen(newOpen);
          }}
          serverId={serverId}
          root={root}
        />
      )}
      {panel === "trash" && <TrashDrawer serverId={serverId} root={root} onClose={() => setPanel(null)} onChanged={refresh} />}
      {panel === "search" && <SearchDrawer serverId={serverId} root={root} start={path} onClose={() => setPanel(null)} onOpen={(p) => (go(parentPath(p)), setOpen(p), setPanel(null))} />}
      <RemoveRootConfirm
        serverId={serverId}
        root={removingRoot}
        onClose={() => setRemovingRoot(null)}
        onRemoved={() => {
          setRootId(null);
          setPath("/");
        }}
      />
      <Confirm
        open={purging !== null}
        onOpenChange={(o) => !o && setPurging(null)}
        title="Delete permanently"
        body={`Delete ${purging ?? 0} item(s) for good? They don't go to the trash and can't be restored.`}
        confirmLabel="Delete permanently"
        onConfirm={() => {
          setPurging(null);
          void bulkDelete(true);
        }}
      />
      {panel === "access" && <AccessPanel serverId={serverId} roots={roots.data?.roots ?? []} current={root} onClose={() => setPanel(null)} />}
      {panel === "roots" && (
        <RootsDialog serverId={serverId} roots={roots.data?.roots ?? []} os={roots.data?.os ?? "linux"} onClose={() => setPanel(null)} onChanged={() => void qc.invalidateQueries({ queryKey: rootsKey(serverId) })} />
      )}
    </div>
  );
}
