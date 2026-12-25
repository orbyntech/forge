import * as Dialog from "@radix-ui/react-dialog";
import * as DropdownMenu from "@radix-ui/react-dropdown-menu";
import { Loader2, type LucideIcon, Maximize2, Minimize2, MoreHorizontal, X } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";

import { readPref, writePref } from "../../app/prefs";
import { Button } from "./buttons";
import { Field, Input } from "./form";

export function Modal({
  open,
  onOpenChange,
  title,
  description,
  children,
  wide,
  width,
  fill,
}: {
  open: boolean;
  onOpenChange: (o: boolean) => void;
  title: string;
  description?: string;
  children: ReactNode;
  wide?: boolean;
  /** Explicit width in px (e.g. an editor beside a preview); overrides `wide`. */
  width?: number;
  /** The dialog does not scroll; its child is a flex column that scrolls its own body and pins a footer. */
  fill?: boolean;
}) {
  return (
    <Dialog.Root open={open} onOpenChange={onOpenChange}>
      <Dialog.Portal>
        <Dialog.Overlay className="dlg-overlay fixed inset-0 z-40 bg-black/40 backdrop-blur-[2px]" />
        <Dialog.Content
          className={`dlg-content fixed top-[8vh] left-1/2 z-50 max-h-[84vh] -translate-x-1/2 ${fill ? "flex flex-col overflow-hidden" : "overflow-y-auto"} rounded-xl border border-line bg-panel p-5 shadow-[var(--shadow-pop)]`}
          style={{ width: `min(${width ?? (wide ? 720 : 480)}px, calc(100vw - 32px))` }}
        >
          <div className={`mb-4 flex items-start justify-between gap-4 ${fill ? "shrink-0" : ""}`}>
            <div>
              <Dialog.Title className="text-base font-semibold">{title}</Dialog.Title>
              <Dialog.Description className="mt-1 text-muted">{description ?? ""}</Dialog.Description>
            </div>
            <Dialog.Close aria-label="Close" className="text-muted hover:text-fg">
              <X className="size-5" />
            </Dialog.Close>
          </div>
          {fill ? <div className="flex min-h-0 flex-1 flex-col">{children}</div> : children}
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

const DRW_KEY = "forge.drawer.w";
const DRW_MIN = 380;
const DRW_DEF = 440;
const DRW_WIDE = 820;

const drawerMax = () => Math.max(DRW_MIN, window.innerWidth - 96);
const clampW = (w: number) => Math.round(Math.min(drawerMax(), Math.max(DRW_MIN, w)));

function savedWidth(wide?: boolean): number {
  if (wide) return clampW(DRW_WIDE);
  const v = Number(readPref(DRW_KEY));
  return clampW(Number.isFinite(v) && v > 0 ? v : DRW_DEF);
}

/**
 * Right-hand drawer for short forms and details (redesign `.drawer`).
 * Resizable: drag the left edge, use the arrow keys on it, or toggle
 * 440/820 px with the header button; double-click the edge to reset. The
 * width is remembered. Content adapts through the `drw` container queries.
 * Full width on phones.
 */
export function Drawer({
  open,
  onOpenChange,
  title,
  sub,
  footer,
  children,
  wide,
}: {
  open: boolean;
  onOpenChange: (o: boolean) => void;
  title: string;
  /** A short line under the title. */
  sub?: ReactNode;
  /** Pinned footer (buttons). Without it the body holds its own actions. */
  footer?: ReactNode;
  children: ReactNode;
  /** Opens at 820 px (editors, tables) instead of the remembered width. */
  wide?: boolean;
}) {
  const [width, setWidth] = useState(() => savedWidth(wide));
  const [resizing, setResizing] = useState(false);
  const set = (w: number, save: boolean) => {
    const c = clampW(w);
    setWidth(c);
    if (save && !wide) writePref(DRW_KEY, String(c));
    return c;
  };
  const onPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    e.preventDefault();
    const grip = e.currentTarget;
    grip.setPointerCapture(e.pointerId);
    const x0 = e.clientX;
    const w0 = width;
    setResizing(true);
    const move = (ev: PointerEvent) => set(w0 + (x0 - ev.clientX), false);
    const up = (ev: PointerEvent) => {
      setResizing(false);
      set(w0 + (x0 - ev.clientX), true);
      grip.removeEventListener("pointermove", move);
      grip.removeEventListener("pointerup", up);
      grip.removeEventListener("pointercancel", up);
    };
    grip.addEventListener("pointermove", move);
    grip.addEventListener("pointerup", up);
    grip.addEventListener("pointercancel", up);
  };
  const onGripKey = (e: React.KeyboardEvent) => {
    const d = e.key === "ArrowLeft" ? 40 : e.key === "ArrowRight" ? -40 : 0;
    if (d) {
      e.preventDefault();
      set(width + d, true);
    } else if (e.key === "Home") {
      e.preventDefault();
      set(drawerMax(), true);
    } else if (e.key === "End") {
      e.preventDefault();
      set(DRW_MIN, true);
    }
  };
  const isWide = width >= 700;
  const size = width < 520 ? "s" : width < 760 ? "m" : "l";

  return (
    <Dialog.Root open={open} onOpenChange={onOpenChange}>
      <Dialog.Portal>
        <Dialog.Overlay className="dlg-overlay fixed inset-0 z-40 bg-black/30 backdrop-blur-[3px]" />
        <Dialog.Content
          className={`drawer drawer-content fixed top-0 right-0 z-50 ${resizing ? "resizing" : ""}`}
          data-size={size}
          style={{ width }}
          aria-describedby={undefined}
        >
          <div
            className="drw-grip"
            role="separator"
            aria-orientation="vertical"
            aria-label="Resize drawer"
            aria-valuenow={width}
            tabIndex={0}
            title="Drag to resize · double-click to reset"
            onPointerDown={onPointerDown}
            onKeyDown={onGripKey}
            onDoubleClick={() => {
              // An empty value reads as "not saved", so the next drawer opens at the default.
              writePref(DRW_KEY, "");
              set(wide ? DRW_WIDE : DRW_DEF, false);
            }}
          >
            <i />
          </div>
          <div className="hd">
            <div className="grow">
              <Dialog.Title asChild>
                <h2>{title}</h2>
              </Dialog.Title>
              {sub && <div className="xs muted">{sub}</div>}
            </div>
            <button
              type="button"
              className="iconbtn drw-tool"
              title={isWide ? "Narrow drawer" : "Widen drawer"}
              aria-label={isWide ? "Narrow drawer" : "Widen drawer"}
              onClick={() => set(isWide ? DRW_DEF : DRW_WIDE, true)}
            >
              {isWide ? <Minimize2 className="i" /> : <Maximize2 className="i" />}
            </button>
            <Dialog.Close className="iconbtn" aria-label="Close">
              <X className="i" />
            </Dialog.Close>
          </div>
          <div className="bd">{children}</div>
          {footer && <div className="ft">{footer}</div>}
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

export function Confirm({
  open,
  onOpenChange,
  title,
  body,
  confirmLabel,
  onConfirm,
  busy,
  disabled,
  cancelLabel = "Cancel",
  confirmVariant = "danger",
}: {
  open: boolean;
  onOpenChange: (o: boolean) => void;
  title: string;
  body: ReactNode;
  confirmLabel: string;
  onConfirm: () => void;
  busy?: boolean;
  /** Confirm is unavailable; say why in `body`. */
  disabled?: boolean;
  /** Label of the dismiss button (e.g. "Keep running" when the action itself is a cancel). */
  cancelLabel?: string;
  /** `primary` for an ordinary action that only wants a second look. */
  confirmVariant?: "danger" | "primary";
}) {
  return (
    <Modal open={open} onOpenChange={onOpenChange} title={title}>
      <div className="text-muted">{body}</div>
      <div className="mt-5 flex justify-end gap-2">
        <Button onClick={() => onOpenChange(false)}>{cancelLabel}</Button>
        <Button variant={confirmVariant} onClick={onConfirm} disabled={busy || disabled}>
          {busy && <Loader2 className="size-4 animate-spin" />}
          {confirmLabel}
        </Button>
      </div>
    </Modal>
  );
}

export interface RowAction {
  label: string;
  icon?: LucideIcon;
  onSelect: () => void;
  disabled?: boolean;
  /** Why a disabled action is unavailable; shown under its label. */
  hint?: string;
  /** Destructive actions are shown in red, after a separator. */
  danger?: boolean;
  /** Highlight colour by the action's nature: `ok` start, `warn` restart, `bad` stop, `accent` logs and views. */
  tone?: ActionTone;
  hidden?: boolean;
}

/**
 * A destructive confirmation; with `word`, the user has to type it first.
 * `onConfirm` resolves true to close the dialog.
 */
export function TypedConfirm({
  open,
  onOpenChange,
  title,
  body,
  word,
  wordLabel = "Type the name to confirm",
  confirmLabel = "Delete",
  busyLabel = "Deleting…",
  onConfirm,
}: {
  open: boolean;
  onOpenChange(o: boolean): void;
  title: string;
  body: string;
  word?: string;
  wordLabel?: string;
  confirmLabel?: string;
  busyLabel?: string;
  onConfirm(): Promise<boolean>;
}) {
  const [typed, setTyped] = useState("");
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    if (open) setTyped("");
  }, [open]);
  const ready = !word || typed.trim() === word;
  return (
    <Modal open={open} onOpenChange={onOpenChange} title={title}>
      <form
        className="space-y-4"
        onSubmit={async (e) => {
          e.preventDefault();
          if (!ready) return;
          setBusy(true);
          const ok = await onConfirm();
          setBusy(false);
          if (ok) onOpenChange(false);
        }}
      >
        <p className="text-sm-dense break-all text-muted">{body}</p>
        {word && (
          <Field label={wordLabel} hint={<span className="font-mono">{word}</span>}>
            <Input value={typed} onChange={(e) => setTyped(e.target.value)} autoComplete="off" spellCheck={false} autoFocus />
          </Field>
        )}
        <div className="flex justify-end gap-2">
          <Button type="button" variant="ghost" onClick={() => onOpenChange(false)}>
            Cancel
          </Button>
          <Button type="submit" variant="danger" disabled={!ready || busy}>
            {busy ? busyLabel : confirmLabel}
          </Button>
        </div>
      </form>
    </Modal>
  );
}

/** Per-row "⋯" menu: replaces inline links and buttons at the end of table rows. Pair it with `useRowMenu` for right-click. */
export function RowMenu({ actions, label = "Actions" }: { actions: RowAction[]; label?: string }) {
  if (!actions.some((a) => !a.hidden)) return null;
  return (
    <DropdownMenu.Root modal={false}>
      <DropdownMenu.Trigger asChild>
        <button aria-label={label} className="press inline-grid size-8 place-items-center rounded-md text-muted hover:bg-panel-2 focus-visible:outline-2 focus-visible:outline-accent hover:text-fg data-[state=open]:bg-panel-2 data-[state=open]:text-fg">
          <MoreHorizontal className="size-4" />
        </button>
      </DropdownMenu.Trigger>
      <DropdownMenu.Portal>
        <DropdownMenu.Content align="end" sideOffset={4} className={menuContent}>
          <MenuItems actions={actions} />
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>
  );
}

const menuContent = "pop-in z-50 min-w-[168px] rounded-lg border border-line bg-panel p-1 shadow-[var(--shadow-pop)]";

/** Where a context menu opens (viewport coordinates) and what it shows. */
export interface PointerMenuState {
  x: number;
  y: number;
  actions: RowAction[];
  label?: string;
}

/** The context-menu position for a mouse or keyboard (Shift+F10 / Menu key) event. */
export function menuPoint(ev: { clientX?: number; clientY?: number; currentTarget: Element }): { x: number; y: number } {
  if (ev.clientX || ev.clientY) return { x: ev.clientX ?? 0, y: ev.clientY ?? 0 };
  const r = ev.currentTarget.getBoundingClientRect();
  return { x: r.left + Math.min(r.width, 48), y: r.top + r.height };
}

/**
 * Right-click menu: the same items and styling as `RowMenu`, anchored at the pointer.
 * Built on the dropdown menu with an invisible trigger at the pointer, so no extra package.
 */
export function PointerMenu({ menu, onClose }: { menu: PointerMenuState | null; onClose: () => void }) {
  if (!menu || !menu.actions.some((a) => !a.hidden)) return null;
  return (
    <DropdownMenu.Root key={`${menu.x},${menu.y}`} open modal={false} onOpenChange={(o) => !o && onClose()}>
      {/* The anchor lives on <body>: under a transformed or filtered ancestor
          (animated panels), `position: fixed` is relative to that ancestor and
          the menu would open away from the pointer. */}
      {createPortal(
        <DropdownMenu.Trigger asChild>
          <span aria-hidden className="pointer-events-none fixed size-0" style={{ left: menu.x, top: menu.y }} />
        </DropdownMenu.Trigger>,
        document.body,
      )}
      <DropdownMenu.Portal>
        <DropdownMenu.Content
          aria-label={menu.label}
          align="start"
          side="bottom"
          sideOffset={2}
          collisionPadding={8}
          onCloseAutoFocus={(e) => e.preventDefault()}
          className={menuContent}
        >
          <MenuItems actions={menu.actions} />
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>
  );
}

/**
 * Right-click for table rows that have a `RowMenu`: spread `rowProps(actions, label)`
 * on the `<tr>` and render `menu` once. The same `actions` feed both menus.
 * The browser menu stays on links, form fields and selected text (open in a
 * new tab, paste, copy). Shift+F10 and the Menu key open it from a focused
 * button in the row (they fire `contextmenu` at the focused element).
 */
export function useRowMenu() {
  const [state, setState] = useState<PointerMenuState | null>(null);
  const rowProps = (actions: RowAction[], label?: string) => ({
    onContextMenu: (ev: React.MouseEvent<HTMLElement>) => {
      if (!actions.some((a) => !a.hidden)) return;
      const t = ev.target as HTMLElement | null;
      if (t?.closest("a[href],input,textarea,select,[contenteditable],.monaco-editor")) return;
      const sel = window.getSelection();
      if (sel && !sel.isCollapsed && sel.toString().trim() && ev.currentTarget.contains(sel.anchorNode)) return;
      ev.preventDefault();
      setState({ ...menuPoint(ev), actions, label });
    },
  });
  return { rowProps, menu: <PointerMenu menu={state} onClose={() => setState(null)} /> };
}

/** Menu body shared by `RowMenu` and `PointerMenu`: normal items, a separator, then destructive items in red. */
export type ActionTone = "ok" | "warn" | "bad" | "accent";

const toneHighlight: Record<ActionTone, string> = {
  ok: "data-[highlighted]:bg-ok-soft data-[highlighted]:text-ok",
  warn: "data-[highlighted]:bg-warn-soft data-[highlighted]:text-warn",
  bad: "data-[highlighted]:bg-bad-soft data-[highlighted]:text-bad",
  accent: "data-[highlighted]:bg-accent-soft data-[highlighted]:text-accent",
};

/** Hover colour of a lifecycle button or icon button by its nature; disabled buttons fade and stay grey. */
export const actionHover: Record<ActionTone, string> = {
  ok: "enabled:hover:bg-ok-soft enabled:hover:text-ok disabled:opacity-40 disabled:cursor-not-allowed",
  warn: "enabled:hover:bg-warn-soft enabled:hover:text-warn disabled:opacity-40 disabled:cursor-not-allowed",
  bad: "enabled:hover:bg-bad-soft enabled:hover:text-bad disabled:opacity-40 disabled:cursor-not-allowed",
  accent: "enabled:hover:bg-accent-soft enabled:hover:text-accent disabled:opacity-40 disabled:cursor-not-allowed",
};

function MenuItems({ actions }: { actions: RowAction[] }) {
  const shown = actions.filter((a) => !a.hidden);
  const normal = shown.filter((a) => !a.danger);
  const danger = shown.filter((a) => a.danger);
  const item = (a: RowAction) => (
    <DropdownMenu.Item
      key={a.label}
      disabled={a.disabled}
      onSelect={a.onSelect}
      title={a.disabled ? a.hint : undefined}
      className={`flex cursor-pointer items-center gap-2 rounded px-2.5 py-1.5 text-sm-dense outline-none transition-colors duration-[var(--motion-fast)] select-none data-[disabled]:cursor-default ${a.disabled && a.hint ? "data-[disabled]:opacity-60" : "data-[disabled]:opacity-40"} ${
        a.danger ? "text-bad data-[highlighted]:bg-bad-soft" : a.tone && !a.disabled ? toneHighlight[a.tone] : "data-[highlighted]:bg-panel-2"
      }`}
    >
      {a.icon && <a.icon className="size-4 shrink-0 opacity-80" />}
      <span className="min-w-0 flex-1">
        {a.label}
        {a.disabled && a.hint && <span className="block max-w-[220px] text-2xs leading-tight text-muted">{a.hint}</span>}
      </span>
    </DropdownMenu.Item>
  );
  return (
    <>
      {normal.map(item)}
      {normal.length > 0 && danger.length > 0 && <DropdownMenu.Separator className="my-1 h-px bg-line" />}
      {danger.map(item)}
    </>
  );
}
