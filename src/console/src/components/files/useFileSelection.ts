// The explorer's selection: the focused row, the multi-selection and the
// anchor that Shift-click extends from.
import { useEffect, useRef, useState, type Dispatch, type SetStateAction } from "react";

import type { FileEntry } from "../../api/files";
import type { Dialog } from "./EntryDialog";

/** Selection state over the entries of the current folder. */
export function useFileSelection(entries: FileEntry[]) {
  const [selected, setSelected] = useState<string | null>(null);
  // Multi-selection (names in the current folder) and the last clicked row.
  const [checked, setChecked] = useState<Set<string>>(new Set());
  const anchor = useRef<string | null>(null);

  /** Click with Ctrl/Cmd toggles, Shift selects a range, plain selects one. */
  const pick = (ev: React.MouseEvent, name: string) => {
    if (ev.shiftKey && anchor.current) {
      const names = entries.map((x) => x.name);
      const [a, b] = [names.indexOf(anchor.current), names.indexOf(name)].sort((x, y) => x - y);
      if (a !== undefined && b !== undefined && a >= 0) {
        setChecked(new Set(names.slice(a, b + 1)));
        return;
      }
    }
    if (ev.ctrlKey || ev.metaKey) {
      setChecked((c) => {
        const n = new Set(c);
        if (n.has(name)) n.delete(name);
        else n.add(name);
        return n;
      });
    } else {
      setChecked(new Set());
    }
    anchor.current = name;
    setSelected(name);
  };

  return { selected, setSelected, checked, setChecked, anchor, pick };
}

/** F2 renames, Delete trashes the selected row, Ctrl/Cmd+A selects every row; off while a dialog or panel is open or a field has focus. */
export function useExplorerKeys({
  selected,
  dialog,
  panel,
  entries,
  canWrite,
  canDelete,
  setDialog,
  setChecked,
}: {
  selected: string | null;
  dialog: Dialog | null;
  panel: string | null;
  entries: FileEntry[];
  canWrite: boolean;
  canDelete: boolean;
  setDialog: (dialog: Dialog) => void;
  setChecked: Dispatch<SetStateAction<Set<string>>>;
}) {
  useEffect(() => {
    const onKey = (ev: KeyboardEvent) => {
      if (!selected || dialog || panel || (ev.target as HTMLElement)?.closest("input,textarea,.monaco-editor")) return;
      const e = entries.find((x) => x.name === selected);
      if (!e || e.protected) return;
      if (ev.key === "F2" && canWrite && canDelete) setDialog({ kind: "rename", entry: e });
      if (ev.key === "Delete" && canDelete) setDialog({ kind: "delete", entry: e, permanent: ev.shiftKey });
      if (ev.key === "a" && (ev.ctrlKey || ev.metaKey)) {
        ev.preventDefault();
        setChecked(new Set(entries.filter((x) => !x.protected).map((x) => x.name)));
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [selected, dialog, panel, entries, canWrite, canDelete, setDialog, setChecked]);
}
