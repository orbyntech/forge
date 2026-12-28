// What the player and the text of a recording share: a terminal that only
// shows. What it shows is untrusted output of a node, see Player.tsx.
import "@xterm/xterm/css/xterm.css";

import { Unicode11Addon } from "@xterm/addon-unicode11";
import { type ITerminalOptions, Terminal } from "@xterm/xterm";
import { Loader2 } from "lucide-react";
import { useState } from "react";

import { usePrefs } from "../../app/prefs";
import { loadTermPrefs } from "../../app/terminals";
import { termColors } from "../terminal/themes";

/** `plainLines`: output of a command without a terminal, whose lines end without a carriage return. */
export function newScreen(plainLines: boolean, options: ITerminalOptions): Terminal {
  const t = new Terminal({
    allowProposedApi: true,
    convertEol: plainLines,
    cursorBlink: false,
    disableStdin: true,
    fontFamily: '"JetBrains Mono", "Cascadia Code", Menlo, Consolas, monospace',
    lineHeight: 1.15,
    // What a node sent does not belong in the browser's console either.
    logLevel: "off",
    ...options,
  });
  t.loadAddon(new Unicode11Addon());
  t.unicode.activeVersion = "11";
  // Links (OSC 8) stay text.
  t.parser.registerOscHandler(8, () => true);
  return t;
}

/** The colours of the person's terminal. */
export function useScreenColors() {
  const [themeId] = useState(() => loadTermPrefs().themeId);
  return termColors(themeId, usePrefs().theme);
}

export const Drawing = () => (
  <span role="status" className="absolute top-2 right-2 z-10 inline-flex items-center gap-1.5 rounded-md border border-line bg-panel px-2 py-1 text-xs text-muted">
    <Loader2 aria-hidden className="size-3.5 animate-spin" /> Drawing
  </span>
);
