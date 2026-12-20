// KPI illustrations from the redesign (_components.md, "KPI card"): a smooth
// area or step chart, bars with a colour per bar, and a segmented breakdown
// bar. Each chart carries a caption that names the metric and the window, and
// shows a crosshair, a marker and a compact tooltip on hover. Styles: `.mc`,
// `.kv-bars`, `.kv-seg`, `.mtip` in styles/forge.css.
import { type PointerEvent, useId, useState } from "react";
import { createPortal } from "react-dom";

/** Chart colours, as theme tokens. */
type MiniColor = "acc" | "acc2" | "ok" | "warn" | "bad" | "teal" | "vio" | "mute";

const COLOR: Record<MiniColor, string> = {
  acc: "var(--color-accent)",
  acc2: "var(--color-accent-2)",
  ok: "var(--color-ok)",
  warn: "var(--color-warn)",
  bad: "var(--color-bad)",
  teal: "var(--color-teal)",
  vio: "var(--color-violet)",
  mute: "var(--color-line-strong)",
};

/** One value of a mini chart; `null` is a gap (no data) and draws as zero. */
export interface MiniPoint {
  v: number | null;
  /** Tooltip label (time or name). */
  label: string;
  /** Extra tooltip text, e.g. "1 failed". */
  note?: string;
  /** Bar colour (bars only). */
  color?: MiniColor;
}

interface Tip {
  i: number;
  x: number;
  y: number;
}

function Tooltip({ tip, p, unit }: { tip: Tip | null; p: MiniPoint[]; unit: string }) {
  const pt = tip ? p[tip.i] : undefined;
  if (!tip || !pt) return null;
  return createPortal(
    <div className="mtip" style={{ display: "flex", left: Math.max(6, Math.min(window.innerWidth - 180, tip.x - 60)), top: tip.y - 30 }} role="presentation">
      <span className="mt-l">{pt.label}</span>
      <b>{pt.v === null ? "—" : `${pt.v.toLocaleString()}${unit}`}</b>
      {pt.note && <span className="mt-x">{pt.note}</span>}
    </div>,
    document.body,
  );
}

/** Smooth area (or step) chart with a gradient fill. */
export function MiniArea({ points, unit = "", color = "acc", caption, step, max }: { points: MiniPoint[]; unit?: string; color?: MiniColor; caption: string; step?: boolean; max?: number }) {
  const id = useId().replace(/:/g, "");
  const [tip, setTip] = useState<Tip | null>(null);
  const vals = points.map((p) => p.v ?? 0);
  const n = vals.length;
  const c = COLOR[color];
  const W = 120;
  const H = 40;
  const mx = (max ?? Math.max(...vals, 1)) * 1.1;
  const X = (i: number) => (n < 2 ? W / 2 : (i / (n - 1)) * W);
  const Y = (v: number) => H - (v / mx) * (H - 3) - 1.5;
  let d = n ? `M${X(0)},${Y(vals[0] ?? 0)}` : "";
  for (let i = 1; i < n; i++) {
    const a = vals[i - 1] ?? 0;
    const b = vals[i] ?? 0;
    if (step) d += ` H${X(i)} V${Y(b)}`;
    else {
      const xm = (X(i - 1) + X(i)) / 2;
      d += ` C${xm},${Y(a)} ${xm},${Y(b)} ${X(i)},${Y(b)}`;
    }
  }
  const move = (e: PointerEvent<HTMLDivElement>) => {
    if (!n) return;
    const r = e.currentTarget.getBoundingClientRect();
    const i = Math.max(0, Math.min(n - 1, Math.round(((e.clientX - r.left) / r.width) * (n - 1))));
    const yp = 1 - (vals[i] ?? 0) / mx;
    setTip({ i, x: r.left + (X(i) / W) * r.width, y: r.top + yp * r.height });
  };
  const hov = tip ? tip.i : -1;
  const xp = hov >= 0 ? (X(hov) / W) * 100 : 0;
  const yp = hov >= 0 ? (Y(vals[hov] ?? 0) / H) * 100 : 0;
  return (
    <div className={`mc ${tip ? "hov" : ""}`} style={{ ["--mc" as string]: c }} aria-label={caption} role="img">
      <div className="mc-plot" onPointerMove={move} onPointerLeave={() => setTip(null)}>
        <svg viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" aria-hidden>
          <defs>
            <linearGradient id={id} x1="0" y1="0" x2="0" y2="1">
              <stop offset="0" stopColor={c} stopOpacity=".35" />
              <stop offset="1" stopColor={c} stopOpacity="0" />
            </linearGradient>
          </defs>
          {n > 0 && <path d={`${d} L${X(n - 1)},${H} L${X(0)},${H} Z`} fill={`url(#${id})`} />}
          {n > 0 && <path d={d} fill="none" stroke={c} strokeWidth="1.8" strokeLinejoin="round" strokeLinecap="round" vectorEffect="non-scaling-stroke" />}
        </svg>
        <span className="mc-x" style={{ left: `${xp}%` }} />
        <span className="mc-dot" style={{ left: `${xp}%`, top: `${yp}%` }} />
      </div>
      <div className="mc-cap">{caption}</div>
      <Tooltip tip={tip} p={points} unit={unit} />
    </div>
  );
}

/** Bars, each with its own colour and a hover tooltip. */
export function MiniBars({ points, unit = "", color = "acc", caption }: { points: MiniPoint[]; unit?: string; color?: MiniColor; caption: string }) {
  const [tip, setTip] = useState<Tip | null>(null);
  const mx = Math.max(...points.map((p) => p.v ?? 0), 1);
  return (
    <div className={`mc mc-bar ${tip ? "hov" : ""}`} aria-label={caption} role="img">
      <div className="mc-plot" onPointerLeave={() => setTip(null)}>
        <div className="kv-bars">
          {points.map((p, i) => (
            <i
              key={i}
              className={tip?.i === i ? "on" : ""}
              style={{ height: `${Math.max(6, ((p.v ?? 0) / mx) * 100)}%`, background: COLOR[p.color ?? color] }}
              onPointerEnter={(e) => {
                const r = e.currentTarget.getBoundingClientRect();
                setTip({ i, x: r.left + r.width / 2, y: r.top });
              }}
            />
          ))}
        </div>
      </div>
      <div className="mc-cap">{caption}</div>
      <Tooltip tip={tip} p={points} unit={unit} />
    </div>
  );
}

/** How a total breaks down: a segmented bar and a legend. */
export function SegBar({ parts }: { parts: { v: number; color: MiniColor; label: string }[] }) {
  return (
    <div className="kv-seg" aria-label={parts.map((p) => `${p.label} ${p.v}`).join(", ")} role="img">
      <div className="sb">
        {parts.map((p) => (
          <i key={p.label} style={{ flex: Math.max(p.v, 0), background: COLOR[p.color] }} />
        ))}
      </div>
      <div className="lg">
        {parts.map((p) => (
          <span key={p.label}>
            <b style={{ background: COLOR[p.color] }} />
            {p.label} {p.v}
          </span>
        ))}
      </div>
    </div>
  );
}

/** Hour labels for buckets (`14:00`). */
export const hourLabel = (t: number) => new Date(t).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", hour12: false });
/** Day labels for buckets (`Mon 12`). */
export const dayLabel = (t: number) => new Date(t).toLocaleDateString([], { weekday: "short", day: "numeric" });
