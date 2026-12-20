import { ChevronDown, Radio, Trash2 } from "lucide-react";
import { useEffect, useRef, useState } from "react";

import type { LiveEvent } from "../api/types";

export interface StreamLine {
  at: number;
  text: string;
  tone: "info" | "ok" | "warn" | "bad";
}

/** Formats a live event as one console line. */
export function eventLine(ev: LiveEvent): StreamLine {
  const at = Date.now();
  if (ev.type === "job") {
    const tone = ev.status === "failed" ? "bad" : ev.status === "succeeded" ? "ok" : "info";
    return { at, tone, text: `job ${ev.job_id.slice(0, 8)} ${ev.kind} → ${ev.status}${ev.step ? ` · step ${ev.step}` : ""}` };
  }
  const tone = ev.status === "online" ? "ok" : ev.status === "offline" ? "warn" : ev.status === "revoked" ? "bad" : "info";
  return { at, tone, text: `node ${ev.server_id.slice(0, 8)} → ${ev.status}` };
}


/** Level chip per tone, reusing the log level colours (`.lchip.lv-*`). */
const LEVEL = { info: ["lv-inf", "INF"], ok: ["lv-inf", "OK"], warn: ["lv-wrn", "WRN"], bad: ["lv-err", "ERR"] } as const;

/**
 * Bottom console dock (`.dock`): streams live job and node events. Browser
 * SSH, RDP and SQL sessions open in their own terminal dock.
 */
export function BottomDrawer({ open, onClose, lines, onClear }: { open: boolean; onClose: () => void; lines: StreamLine[]; onClear: () => void }) {
  const end = useRef<HTMLDivElement>(null);
  const [follow, setFollow] = useState(true);

  useEffect(() => {
    if (follow) end.current?.scrollIntoView({ block: "end" });
  }, [lines, follow]);

  if (!open) return null;

  return (
    <section aria-label="Event stream" className="dock" style={{ position: "relative", left: 0, height: 260, flex: "none", zIndex: "auto" }}>
      <div className="dock-bar">
        <div className="dock-tabs" role="tablist" aria-label="Console tabs">
          <button type="button" role="tab" aria-selected className="dock-tab on">
            <Radio />
            Live events
            <span className="faint">{lines.length}</span>
          </button>
        </div>
        <span className="grow" />
        <button type="button" className={`dock-tab ${follow ? "on" : ""}`} aria-pressed={follow} onClick={() => setFollow((f) => !f)} title="Keep the newest event in view">
          Follow
        </button>
        <button type="button" className="iconbtn sm" onClick={onClear} aria-label="Clear events" title="Clear">
          <Trash2 className="i" />
        </button>
        <button type="button" className="iconbtn sm" onClick={onClose} aria-label="Close console" title="Close">
          <ChevronDown className="i" />
        </button>
      </div>
      <div className="dock-logs" style={{ flex: 1, minHeight: 0 }} role="log" aria-live="polite">
        {lines.length === 0 && <div className="dl"><span className="faint">Waiting for events… jobs and node status changes appear here live.</span></div>}
        {lines.map((l, i) => {
          const [lv, tag] = LEVEL[l.tone];

          return (
            <div key={i} className={`dl ${lv}`}>
              <span className="ts">{new Date(l.at).toLocaleTimeString([], { hour12: false })}</span>
              <span className="lchip">{tag}</span>
              <span className="msg">{l.text}</span>
            </div>
          );
        })}
        <div ref={end} />
      </div>
    </section>
  );
}
