import { ArrowDown } from "lucide-react";
import { type ReactNode, useLayoutEffect, useRef, useState } from "react";

import type { LogLevel } from "../../api/logs";
import { AnsiText } from "../logColor";
import { LEVEL } from "../logs/levels";
import { time } from "../ui";
import type { OutputLine } from "./logLines";

/** Tag and text colour per level, from the console's own tokens so both console themes work. */
const TONE: Record<LogLevel, { tag: string; text: string }> = {
  Verbose: { tag: "text-term-muted", text: "text-term-muted" },
  Debug: { tag: "text-term-muted", text: "text-term-muted" },
  Information: { tag: "text-term-prompt", text: "" },
  Warning: { tag: "text-term-warn", text: "text-term-warn" },
  Error: { tag: "text-term-bad", text: "text-term-bad" },
  Fatal: { tag: "text-term-bad", text: "text-term-bad font-semibold" },
};

/** Closer to the end than this still counts as reading the newest line. */
const NEAR_END = 40;

/**
 * Output as a terminal prints it: oldest first, newest at the bottom. It stays
 * on the newest line until you scroll up, and keeps your place when older
 * lines are added above.
 */
export function LogConsole({ lines, label, head }: { lines: OutputLine[]; label: string; head?: ReactNode }) {
  const box = useRef<HTMLDivElement>(null);
  const [stick, setStick] = useState(true);
  const seen = useRef<{ first?: string; height: number }>({ height: 0 });
  const first = lines[0]?.key;
  const last = lines[lines.length - 1]?.key;

  useLayoutEffect(() => {
    const el = box.current;
    if (!el) return;
    const before = seen.current;
    const prepended = before.first !== undefined && before.first !== first && lines.some((l) => l.key === before.first);
    if (stick) el.scrollTop = el.scrollHeight;
    else if (prepended) el.scrollTop += el.scrollHeight - before.height;
    seen.current = { first, height: el.scrollHeight };
  }, [lines, first, last, stick]);

  return (
    <div className="ct-console">
      <div
        ref={box}
        role="log"
        aria-live="off"
        aria-label={label}
        tabIndex={0}
        className="log-console ct-out bg-term text-term-fg"
        onScroll={(e) => {
          const el = e.currentTarget;
          setStick(el.scrollHeight - el.scrollTop - el.clientHeight < NEAR_END);
        }}
      >
        {head}
        {lines.map((l) => {
          const tone = l.level && TONE[l.level];
          return (
            <div key={l.key} className="ct-row">
              {l.ts !== undefined && (
                <time className="text-term-muted" title={time(l.ts)}>
                  {stamp(l.ts)}
                </time>
              )}
              <span className={`ct-lv ${tone?.tag ?? ""}`}>{l.level && LEVEL[l.level].short}</span>
              <span className={`ct-msg ${l.ansi ? "" : (tone?.text ?? "")}`}>{l.ansi ? <AnsiText line={l.ansi} /> : l.text}</span>
            </div>
          );
        })}
      </div>
      {!stick && (
        <button type="button" className="btn sm ct-latest" onClick={() => setStick(true)}>
          <ArrowDown className="i" />
          Newest
        </button>
      )}
    </div>
  );
}

/** Time of day today, with the date on any other day. */
function stamp(ts: number): string {
  const d = new Date(ts);
  const clock = d.toLocaleTimeString([], { hour12: false });
  return d.toDateString() === new Date().toDateString() ? clock : `${d.toLocaleDateString([], { month: "short", day: "2-digit" })} ${clock}`;
}
