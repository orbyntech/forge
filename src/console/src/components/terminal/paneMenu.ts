// The right-click menu of a terminal, and the short note over it ("Copied").
import type { Terminal } from "@xterm/xterm";
import { ClipboardCopy, ClipboardPaste, Eraser, TextSelect } from "lucide-react";

import { COPY_BLOCKED, copyText } from "../../lib/clipboard";
import type { PointerMenuState } from "../ui";

/** A short note over the terminal ("Copied"). */
export function flash(text: string) {
  const el = document.createElement("div");
  el.textContent = text;
  el.className = "pointer-events-none fixed bottom-6 left-1/2 z-[100] -translate-x-1/2 rounded-md bg-black/80 px-3 py-1.5 text-xs text-white shadow";
  document.body.appendChild(el);
  setTimeout(() => el.remove(), 1200);
}

/** Copy, paste, select all and clear, for the terminal as it is now. */
export function paneActions(t: Terminal): PointerMenuState["actions"] {
  const canRead = !!navigator.clipboard?.readText && window.isSecureContext;
  return [
    {
      label: "Copy",
      icon: ClipboardCopy,
      disabled: !t.hasSelection(),
      hint: t.hasSelection() ? "Ctrl+C" : "Select text first",
      onSelect: () => {
        void copyText(t.getSelection()).then((ok) => flash(ok ? "Copied" : COPY_BLOCKED));
        t.clearSelection();
        t.focus();
      },
    },
    {
      label: "Paste",
      icon: ClipboardPaste,
      disabled: !canRead,
      hint: canRead ? "Ctrl+V" : "Use Ctrl+V (the browser blocks menu paste over plain HTTP)",
      onSelect: () => {
        void navigator.clipboard
          .readText()
          .then((txt) => txt && t.paste(txt))
          .catch(() => flash("Paste with Ctrl+V"))
          .finally(() => t.focus());
      },
    },
    { label: "Select all", icon: TextSelect, hint: "Ctrl+Shift+A", onSelect: () => t.selectAll() },
    { label: "Clear screen", icon: Eraser, onSelect: () => { t.clear(); t.focus(); } },
  ];
}
