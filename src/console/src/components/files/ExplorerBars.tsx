// The file explorer's bars: the root bar, the path bar and the selection bar.
import { ArrowUp, ChevronRight, Eye, EyeOff, FilePlus, FolderPlus, FolderUp, HardDrive, KeyRound, RefreshCw, Search, Settings2, Trash2, Upload } from "lucide-react";
import { type RefObject, useEffect, useRef } from "react";

import { type FileEntry, type FileRoot, parentPath } from "../../api/files";
import type { Dialog } from "./EntryDialog";
import { ROOT_GROUPS, rootOption, rootTitle } from "./explorerFormat";
import type { useUploadQueue } from "./UploadDialog";
import { UploadIndicator } from "./UploadIndicator";
import { Badge, Button, IconButton, Input, Select, bytes, type RowAction } from "../ui";

/** The explorer's side panels. */
export type ExplorerPanel = "trash" | "search" | "roots" | "access";

/** The root picker, the root's badges and the panel buttons. */
export function RootBar({
  root,
  rootList,
  canWrite,
  mfa,
  onRoot,
  onRemoveRoot,
  onPanel,
}: {
  root: FileRoot;
  rootList: FileRoot[];
  canWrite: boolean;
  mfa: boolean | undefined;
  onRoot: (id: string) => void;
  onRemoveRoot: (root: FileRoot) => void;
  onPanel: (panel: ExplorerPanel) => void;
}) {
  return (
    <div className="flex flex-wrap items-center gap-2 border-b border-line px-3 py-2 text-xs">
      {rootList.length > 1 ? (
        <Select aria-label="Root" className="!w-64" title={rootTitle(root)} value={root.id} onChange={(e) => onRoot(e.target.value)}>
          {ROOT_GROUPS.map(([kind, groupLabel]) => {
            const group = rootList.filter((r) => r.kind === kind);
            if (!group.length) return null;
            return (
              <optgroup key={kind} label={groupLabel}>
                {group.map((r) => (
                  <option key={r.id} value={r.id} title={rootTitle(r)}>
                    {rootOption(r, rootList)}
                  </option>
                ))}
              </optgroup>
            );
          })}
        </Select>
      ) : (
        <Badge tone="muted">{root.label}</Badge>
      )}
      {root.kind !== "node" && (
        <span className="max-w-[28rem] truncate font-mono text-faint" title={rootTitle(root)}>
          {root.container ? `${root.container.slice(0, 12)}:` : ""}
          {root.base}
        </span>
      )}
      <Badge tone="muted">{root.kind}</Badge>
      {root.kind !== "node" && root.permissions.admin && (
        <IconButton label="Remove root" title="Remove this root (the files stay on the node)" onClick={() => onRemoveRoot(root)}>
          <Trash2 className="size-3.5" />
        </IconButton>
      )}
      {root.read_only ? <Badge tone="warn">read-only</Badge> : !root.permissions.write && <Badge tone="muted">view only</Badge>}
      {root.container && <Badge tone="muted">container {root.container.slice(0, 12)}</Badge>}
      {root.kind === "container" && <span className="text-warn">Changes live in the container layer and are lost when it is recreated.</span>}
      {canWrite && !mfa && <span className="text-faint">Changes ask for an MFA check.</span>}
      <span className="ml-auto flex gap-1">
        <Button variant="ghost" onClick={() => onPanel("search")}>
          <Search className="size-4" /> Search
        </Button>
        {root.kind !== "container" && (
          <Button variant="ghost" onClick={() => onPanel("trash")}>
            <Trash2 className="size-4" /> Trash
          </Button>
        )}
        <Button variant="ghost" onClick={() => onPanel("access")} title="Create SFTP Access">
          <KeyRound className="size-4" /> SFTP access
        </Button>
        {root.permissions.admin && (
          <Button variant="ghost" onClick={() => onPanel("roots")}>
            <Settings2 className="size-4" /> Roots
          </Button>
        )}
      </span>
    </div>
  );
}

/** Breadcrumbs, the go-to-path box and the folder buttons. */
export function PathBar({
  root,
  windows,
  path,
  draft,
  onDraft,
  go,
  hidden,
  onToggleHidden,
  onRefresh,
  fetching,
  canWrite,
  onDialog,
  dirRef,
  onUpload,
  queue,
  onUploadOpen,
}: {
  root: FileRoot;
  windows: boolean;
  path: string;
  draft: string;
  onDraft: (draft: string) => void;
  go: (path: string) => void;
  hidden: boolean;
  onToggleHidden: () => void;
  onRefresh: () => void;
  fetching: boolean;
  canWrite: boolean;
  onDialog: (dialog: Dialog) => void;
  dirRef: RefObject<HTMLInputElement | null>;
  onUpload: (items: { file: File; rel: string }[]) => Promise<void>;
  queue: ReturnType<typeof useUploadQueue>;
  onUploadOpen: () => void;
}) {
  const crumbs = path.split("/").filter(Boolean);
  // A long path scrolls inside the box while it is edited; at rest it shows
  // from its start, so the leading "/" never hides (the browser keeps the
  // scroll on blur and on a new value).
  const box = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (box.current && document.activeElement !== box.current) box.current.scrollLeft = 0;
  }, [path]);
  return (
    <div className="flex flex-wrap items-center gap-2 border-b border-line px-3 py-2">
      <IconButton label="Up one level" title={crumbs.length === 0 ? "Already at the top of this root" : "Up one level"} disabled={crumbs.length === 0} onClick={() => go(parentPath(path))}>
        <ArrowUp className="size-4" />
      </IconButton>
      <nav aria-label="Path" className="flex min-w-0 flex-wrap items-center gap-0.5 font-mono text-xs">
        <button className="rounded px-1 hover:bg-panel-2 hover:text-accent" onClick={() => go("/")} title="Root">
          {windows && root.kind === "node" ? <HardDrive className="size-3.5" /> : root.kind === "node" ? "/" : root.label}
        </button>
        {crumbs.map((c, i) => (
          <span key={i} className="flex min-w-0 items-center gap-0.5">
            <ChevronRight className="size-3 shrink-0 text-faint" />
            <button className="max-w-[12rem] truncate rounded px-1 hover:bg-panel-2 hover:text-accent" title={c} onClick={() => go("/" + crumbs.slice(0, i + 1).join("/"))}>
              {c}
            </button>
          </span>
        ))}
      </nav>
      <form
        className="ml-auto flex min-w-0 flex-1 basis-40 items-center gap-2 sm:max-w-sm"
        onSubmit={(e) => {
          e.preventDefault();
          const t = draft.trim();
          go(t.startsWith("/") ? t : `/${t}`);
        }}
      >
        <Input
          ref={box}
          className="min-w-0 font-mono !text-xs"
          aria-label="Go to path"
          title={draft}
          placeholder={windows ? "/C:/Users" : "/var/log"}
          value={draft}
          onChange={(e) => onDraft(e.target.value)}
          onBlur={(e) => (e.currentTarget.scrollLeft = 0)}
        />
      </form>
      <IconButton label={hidden ? "Hide hidden files" : "Show hidden files"} onClick={onToggleHidden}>
        {hidden ? <EyeOff className="size-4" /> : <Eye className="size-4" />}
      </IconButton>
      <IconButton label="Refresh" onClick={onRefresh}>
        <RefreshCw className={`size-4 ${fetching ? "animate-spin" : ""}`} />
      </IconButton>
      {canWrite && (
        <>
          <IconButton label="New folder" onClick={() => onDialog({ kind: "mkdir" })}>
            <FolderPlus className="size-4" />
          </IconButton>
          <IconButton label="New file" onClick={() => onDialog({ kind: "newfile" })}>
            <FilePlus className="size-4" />
          </IconButton>
          <input
            ref={dirRef}
            type="file"
            className="hidden"
            aria-label="Folder to upload"
            // @ts-expect-error: non-standard but supported by every current browser
            webkitdirectory=""
            onChange={(e) => {
              void onUpload(Array.from(e.target.files ?? []).map((file) => ({ file, rel: file.webkitRelativePath || file.name })));
              e.target.value = "";
            }}
          />
          <IconButton label="Upload folder" onClick={() => dirRef.current?.click()}>
            <FolderUp className="size-4" />
          </IconButton>
<UploadIndicator queue={queue} onOpen={onUploadOpen} />
          <Button onClick={onUploadOpen}>
            <Upload className="size-4" /> Upload
          </Button>
        </>
      )}
    </div>
  );
}

/** What is selected, with the bulk actions and Clear. */
export function SelectionBar({ chosen, actions, onClear }: { chosen: FileEntry[]; actions: RowAction[]; onClear: () => void }) {
  return (
    <div className="flex flex-wrap items-center gap-2 border-b border-line bg-accent-soft px-3 py-1.5 text-xs" role="toolbar" aria-label="Selection">
      <span className="font-medium">
        {chosen.length} selected · {bytes(chosen.reduce((n, x) => n + (x.kind === "file" ? x.size : 0), 0))}
      </span>
      {actions
        .filter((a) => !a.hidden)
        .map((a) => (
          <Button key={a.label} variant="ghost" onClick={a.onSelect}>
            {a.icon && <a.icon className={`size-4 ${a.danger ? "text-bad" : ""}`} />} {a.label}
          </Button>
        ))}
      <Button variant="ghost" className="ml-auto" onClick={onClear}>
        Clear
      </Button>
    </div>
  );
}
