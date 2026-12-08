import * as Dialog from "@radix-ui/react-dialog";
import * as DropdownMenu from "@radix-ui/react-dropdown-menu";
import { ChevronDown, Loader2, type LucideIcon, MoreHorizontal, X } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";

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

export function Drawer({ open, onOpenChange, title, children, wide }: { open: boolean; onOpenChange: (o: boolean) => void; title: string; children: ReactNode; wide?: boolean }) {
  return (
    <Dialog.Root open={open} onOpenChange={onOpenChange}>
      <Dialog.Portal>
        <Dialog.Overlay className="dlg-overlay fixed inset-0 z-40 bg-black/30" />
        <Dialog.Content className={`drawer-content fixed top-0 right-0 z-50 h-full ${wide ? "w-[min(880px,100vw)]" : "w-[min(480px,100vw)]"} overflow-y-auto border-l border-line bg-panel p-5 shadow-[var(--shadow-pop)]`}>
          <div className="mb-4 flex items-center justify-between">
            <Dialog.Title className="font-semibold">{title}</Dialog.Title>
            <Dialog.Close aria-label="Close" className="text-muted hover:text-fg">
              <X className="size-5" />
            </Dialog.Close>
          </div>
          <Dialog.Description className="sr-only">{title}</Dialog.Description>
          {children}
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
}) {
  return (
    <Modal open={open} onOpenChange={onOpenChange} title={title}>
      <div className="text-muted">{body}</div>
      <div className="mt-5 flex justify-end gap-2">
        <Button onClick={() => onOpenChange(false)}>{cancelLabel}</Button>
        <Button variant="danger" onClick={onConfirm} disabled={busy || disabled}>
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

/** A labelled button that opens a menu of actions, for one action with several targets (such as one per node). */
export function MenuButton({ actions, children, title }: { actions: RowAction[]; children: ReactNode; title?: string }) {
  if (!actions.some((a) => !a.hidden)) return null;
  return (
    <DropdownMenu.Root modal={false}>
      <DropdownMenu.Trigger asChild>
        <Button title={title} className="data-[state=open]:border-accent/60 data-[state=open]:text-accent">
          {children}
          <ChevronDown className="size-3.5 opacity-70" />
        </Button>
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
