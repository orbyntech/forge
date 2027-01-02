// Everything a session showed as text to scroll, search and copy, without
// playing it. Loaded when needed; for what it shows see Player.tsx.
import { SearchAddon } from "@xterm/addon-search";
import type { Terminal } from "@xterm/xterm";
import { ChevronDown, ChevronUp, Copy, Search } from "lucide-react";
import { type KeyboardEvent, useEffect, useMemo, useRef, useState } from "react";

import { useToast } from "../../app/toast";
import { copyText } from "../../lib/clipboard";
import { SEARCH_DECORATIONS } from "../terminal/themes";
import type { Cast } from "./cast";
import { keepEnd } from "./keepEnd";
import { tookScreen } from "./pace";
import { Painter } from "./painter";
import { Drawing, newScreen, useScreenColors } from "./screen";

/** What a browser keeps without trouble; the file has the rest. */
const LINES = 50_000;
const [SMALLEST, LARGEST] = [9, 13];

export default function TextView({ cast, plainLines }: { cast: Cast; plainLines: boolean }) {
  const box = useRef<HTMLDivElement>(null);
  const term = useRef<Terminal | null>(null);
  const search = useRef<SearchAddon | null>(null);
  const [ready, setReady] = useState(false);
  const [full, setFull] = useState(false);
  const [query, setQuery] = useState("");
  const [found, setFound] = useState<{ resultIndex: number; resultCount: number } | null>(null);
  const colors = useScreenColors();
  const toast = useToast();
  const screenPrograms = useMemo(() => tookScreen(cast), [cast]);

  useEffect(() => {
    const el = box.current;
    if (!el) return;
    let gone = false;
    const t = newScreen(plainLines, { fontSize: LARGEST, scrollback: LINES, scrollOnEraseInDisplay: true });
    // `clear` and `reset` would take away what was shown before them.
    t.parser.registerCsiHandler({ final: "J" }, (p) => p[0] === 3);
    t.parser.registerEscHandler({ final: "c" }, () => true);
    const s = new SearchAddon();
    t.loadAddon(s);
    s.onDidChangeResults(setFound);
    t.attachCustomKeyEventHandler((e) => {
      const scroll: Record<string, () => void> = { ArrowUp: () => t.scrollLines(-1), ArrowDown: () => t.scrollLines(1), PageUp: () => t.scrollPages(-1), PageDown: () => t.scrollPages(1), Home: () => t.scrollToTop(), End: () => t.scrollToBottom() };
      if (e.type === "keydown" && !e.ctrlKey && !e.metaKey && !e.altKey && Object.hasOwn(scroll, e.key)) {
        e.preventDefault();
        scroll[e.key]!();
      }
      // The browser keeps the others: Tab leaves, Ctrl+C copies what is selected.
      return false;
    });
    t.open(el);
    t.textarea?.setAttribute("aria-label", "What the terminal showed");
    const p = new Painter(t, cast);

    /** The width that was recorded, and as many rows as there is room for. */
    const fit = () => {
      const screen = el.querySelector(".xterm-screen");
      if (!screen || !el.clientWidth || !el.clientHeight) return;
      for (let size = LARGEST; size >= SMALLEST; size--) {
        t.options.fontSize = size;
        if (screen.getBoundingClientRect().width <= el.clientWidth - 14) break;
      }
      const row = screen.getBoundingClientRect().height / t.rows;
      if (row) t.resize(t.cols, Math.max(5, Math.floor(el.clientHeight / row)));
    };
    const seen = new ResizeObserver(() => fit());
    const draw = async () => {
      await p.show(cast.events.length);
      if (gone) return;
      setFull(t.buffer.normal.baseY >= LINES);
      // The cursor of a session that is over says nothing.
      t.write("\x1b[?25l");
      await keepEnd(t);
      if (gone) return;
      fit();
      t.scrollToTop();
      seen.observe(el);
      setReady(true);
    };
    void draw();
    term.current = t;
    search.current = s;
    return () => {
      gone = true;
      p.stop();
      seen.disconnect();
      t.dispose();
      term.current = null;
      search.current = null;
      setReady(false);
    };
  }, [cast, plainLines]);

  useEffect(() => {
    if (term.current) term.current.options.theme = colors;
  }, [colors, cast, plainLines]);

  const find = (q: string, back = false) => {
    if (!q) {
      search.current?.clearDecorations();
      term.current?.clearSelection();
      return setFound(null);
    }
    search.current?.[back ? "findPrevious" : "findNext"](q, { decorations: SEARCH_DECORATIONS });
  };
  const onKey = (e: KeyboardEvent) => {
    if (e.key !== "Enter") return;
    e.preventDefault();
    find(query, e.shiftKey);
  };
  const copyAll = () => {
    const t = term.current;
    if (!t) return;
    t.selectAll();
    const text = t.getSelection().trimEnd();
    t.clearSelection();
    void copyText(text).then((ok) => toast(ok ? "Copied" : "The browser did not allow copying", ok ? "ok" : "error"));
  };
  const count = !query || !found ? "" : found.resultCount ? `${found.resultIndex + 1 || "–"} of ${found.resultCount}` : "Not found";

  return (
    <div className="space-y-1.5">
      <div className="overflow-hidden rounded-md border border-line">
        <div className="flex flex-wrap items-center gap-1.5 border-b border-line bg-panel-2/60 px-2 py-1.5 text-xs">
          <label className="fsearch">
            <Search aria-hidden className="size-3.5 shrink-0" />
            <input
              type="search"
              placeholder="Find in the text"
              aria-label="Find in the text"
              value={query}
              disabled={!ready}
              onKeyDown={onKey}
              onChange={(e) => {
                setQuery(e.target.value);
                find(e.target.value);
              }}
            />
          </label>
          <button type="button" className="btn sm ghost" aria-label="Previous" title="Previous (Shift+Enter)" disabled={!found?.resultCount} onClick={() => find(query, true)}>
            <ChevronUp className="i" />
          </button>
          <button type="button" className="btn sm ghost" aria-label="Next" title="Next (Enter)" disabled={!found?.resultCount} onClick={() => find(query)}>
            <ChevronDown className="i" />
          </button>
          <span role="status" className="text-2xs text-muted tabular-nums">
            {count}
          </span>
          <button type="button" className="btn sm ghost ml-auto" disabled={!ready} onClick={copyAll}>
            <Copy className="i" /> Copy all
          </button>
        </div>
        <div className="relative h-[min(52vh,640px)] overflow-x-auto overflow-y-hidden py-1 pl-2" style={{ background: colors.background }}>
          <div ref={box} className="h-full" />
          {!ready && <Drawing />}
        </div>
      </div>
      {(screenPrograms || full) && (
        <ul className="text-xs text-muted">
          {screenPrograms && <li>Programs that take the whole screen, such as vi, are not in the text. Play the recording to see them.</li>}
          {full && <li>These are the last {LINES.toLocaleString("en")} lines. The download has all of them.</li>}
        </ul>
      )}
    </div>
  );
}
