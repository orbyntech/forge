// Plays a recording (D-337). What it shows is untrusted output of a node: it
// goes only into xterm, links in it do nothing, and nothing xterm would answer
// is sent anywhere, because nobody listens to its data. Loaded when needed.
import "@xterm/xterm/css/xterm.css";

import { Unicode11Addon } from "@xterm/addon-unicode11";
import { Terminal } from "@xterm/xterm";
import { Loader2, Pause, Play, RotateCcw } from "lucide-react";
import { type KeyboardEvent, useEffect, useMemo, useRef, useState } from "react";

import { usePrefs } from "../../app/prefs";
import { loadTermPrefs } from "../../app/terminals";
import { termColors } from "../terminal/themes";
import { Switch } from "../ui";
import { type Cast, clock, samePlace, shownAt, timesOf } from "./cast";
import { Painter } from "./painter";

const SPEEDS = [1, 2, 4, 8] as const;
const STEP = 5_000;
/** A tab in the background draws nothing, so the time stands still there too. */
const LONGEST_FRAME = 250;
const [SMALLEST, LARGEST] = [5, 15];

interface Props {
  cast: Cast;
  /** Output of a command without a terminal: its lines end without a carriage return. */
  plainLines: boolean;
}

export default function Player({ cast, plainLines }: Props) {
  const root = useRef<HTMLDivElement>(null);
  const [skip, setSkip] = useState(true);
  const [speed, setSpeed] = useState<number>(1);
  const [playing, setPlaying] = useState(true);
  const [at, setAt] = useState(0);
  const times = useMemo(() => timesOf(cast, skip), [cast, skip]);
  const end = times.at(-1) ?? 0;
  const ended = at >= end;
  const running = playing && !ended;

  useEffect(() => root.current?.focus(), []);

  useEffect(() => {
    if (!running) return;
    let last = performance.now();
    let frame = requestAnimationFrame(function tick(now) {
      const passed = Math.min(Math.max(now - last, 0), LONGEST_FRAME) * speed;
      last = now;
      setAt((a) => Math.min(a + passed, end));
      frame = requestAnimationFrame(tick);
    });
    return () => cancelAnimationFrame(frame);
  }, [running, speed, end]);

  const seek = (to: number) => setAt(Math.min(Math.max(to, 0), end));
  const toggle = () => {
    if (ended) setAt(0);
    setPlaying(ended || !playing);
  };
  const onKey = (e: KeyboardEvent) => {
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    // A button and a switch keep their own Space.
    if (e.key === " " && (e.target as HTMLElement).closest("button, input[type=checkbox], [role=switch]")) return;
    const keys: Record<string, () => void> = { " ": toggle, ArrowLeft: () => seek(at - STEP), ArrowRight: () => seek(at + STEP), Home: () => seek(0), End: () => seek(end) };
    const act = Object.hasOwn(keys, e.key) ? keys[e.key] : undefined;
    if (!act) return;
    e.preventDefault();
    act();
  };
  const [Icon, label] = ended ? [RotateCcw, "Play again"] : playing ? [Pause, "Pause"] : [Play, "Play"];

  return (
    <div ref={root} tabIndex={-1} role="group" aria-label="Player" className="overflow-hidden rounded-md border border-line outline-none" onKeyDown={onKey}>
      <Screen cast={cast} plainLines={plainLines} shown={shownAt(times, at)} />
      <div className="flex flex-wrap items-center gap-x-3 gap-y-1.5 border-t border-line bg-panel-2/60 px-2 py-1.5 text-xs">
        <button type="button" className="btn sm ghost shrink-0" aria-label={label} title={`${label} (Space)`} onClick={toggle}>
          <Icon className="i" />
        </button>
        <input
          type="range"
          className="h-5 min-w-32 flex-1 basis-40 accent-[var(--color-accent)]"
          aria-label="Position"
          aria-valuetext={`${clock(at)} of ${clock(end)}`}
          title="Left and right arrow: 5 seconds. Home and End: the start and the end"
          min={0}
          max={Math.max(end, 1)}
          step={1}
          value={end ? at : 1}
          onChange={(e) => seek(Number(e.target.value))}
        />
        <span className="shrink-0 font-mono text-2xs text-muted tabular-nums">
          {clock(at)} / {clock(end)}
        </span>
        <div className="seg shrink-0" role="group" aria-label="Speed">
          {SPEEDS.map((x) => (
            <button key={x} type="button" className={speed === x ? "on" : ""} aria-pressed={speed === x} onClick={() => setSpeed(x)}>
              {x}x
            </button>
          ))}
        </div>
        <Switch
          checked={skip}
          onChange={(on) => {
            setAt(samePlace(times, timesOf(cast, on), at));
            setSkip(on);
          }}
          label={<span className="text-xs">Skip long pauses</span>}
          title="Pauses last 2 seconds at most"
        />
      </div>
    </div>
  );
}

/** The recorded screen after `shown` events, as large as fits. */
function Screen({ cast, plainLines, shown }: Props & { shown: number }) {
  const box = useRef<HTMLDivElement>(null);
  const host = useRef<HTMLDivElement>(null);
  const term = useRef<Terminal | null>(null);
  const painter = useRef<Painter | null>(null);
  const [behind, setBehind] = useState(false);
  const [themeId] = useState(() => loadTermPrefs().themeId);
  const colors = termColors(themeId, usePrefs().theme);

  useEffect(() => {
    const [outer, el] = [box.current, host.current];
    if (!outer || !el) return;
    const t = new Terminal({
      allowProposedApi: true,
      convertEol: plainLines,
      cursorBlink: false,
      disableStdin: true,
      fontFamily: '"JetBrains Mono", "Cascadia Code", Menlo, Consolas, monospace',
      fontSize: LARGEST,
      lineHeight: 1.15,
      // What a node sent does not belong in the browser's console either.
      logLevel: "off",
      scrollback: 10_000,
    });
    t.loadAddon(new Unicode11Addon());
    t.unicode.activeVersion = "11";
    // Links (OSC 8) stay text.
    t.parser.registerOscHandler(8, () => true);
    // Keys belong to the player.
    t.attachCustomKeyEventHandler(() => false);
    t.open(el);
    if (t.textarea) t.textarea.tabIndex = -1;

    const fit = () => {
      const screen = el.querySelector(".xterm-screen");
      const [width, height] = [outer.clientWidth - 16, outer.clientHeight - 12];
      if (!screen || width <= 0 || height <= 0) return;
      t.options.fontSize = LARGEST;
      const full = screen.getBoundingClientRect();
      let size = Math.floor(Math.min(1, width / full.width, height / full.height) * LARGEST * 2) / 2;
      // A cell is a whole number of pixels, so a smaller font can still be too large.
      for (; size > SMALLEST; size -= 0.5) {
        t.options.fontSize = size;
        const now = screen.getBoundingClientRect();
        if (now.width <= width && now.height <= height) return;
      }
      t.options.fontSize = SMALLEST;
    };
    const p = new Painter(t, cast, setBehind);
    fit();
    const sized = t.onResize(fit);
    const seen = new ResizeObserver(fit);
    seen.observe(outer);
    term.current = t;
    painter.current = p;
    return () => {
      p.stop();
      seen.disconnect();
      sized.dispose();
      t.dispose();
      term.current = null;
      painter.current = null;
    };
  }, [cast, plainLines]);

  useEffect(() => {
    if (term.current) term.current.options.theme = colors;
  }, [colors, cast, plainLines]);

  useEffect(() => painter.current?.show(shown), [shown, cast, plainLines]);

  return (
    <div ref={box} role="img" aria-label="What the terminal showed" className="relative h-[min(58vh,640px)] overflow-auto px-2 py-1.5" style={{ background: colors.background }}>
      <div ref={host} className="w-max" />
      {behind && (
        <span role="status" className="absolute top-2 right-2 inline-flex items-center gap-1.5 rounded-md border border-line bg-panel px-2 py-1 text-xs text-muted">
          <Loader2 aria-hidden className="size-3.5 animate-spin" /> Drawing
        </span>
      )}
    </div>
  );
}
