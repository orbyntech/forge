/* Reusable components for the Forge mockups.
   shell · table (filter bar, facets, pagination, column view, mobile cards) · treeSelect (nested multi-select)
   · logView (Seq-style events) · tabs · drawer · confirm · popover · info tips · toast · command palette · self-test */
(() => {
  const P = {
    home: '<path d="M3 10.5 12 3l9 7.5V20a1 1 0 0 1-1 1h-5v-6H9v6H4a1 1 0 0 1-1-1z"/>',
    folder: '<path d="M3 6a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>',
    layers: '<path d="m12 3 9 5-9 5-9-5z"/><path d="m3 13 9 5 9-5"/>',
    box: '<path d="M21 8 12 3 3 8v8l9 5 9-5z"/><path d="m3 8 9 5 9-5M12 13v8"/>',
    server: '<rect x="3" y="4" width="18" height="7" rx="2"/><rect x="3" y="13" width="18" height="7" rx="2"/><path d="M7 7.5h.01M7 16.5h.01"/>',
    cluster: '<circle cx="12" cy="5" r="2.5"/><circle cx="5" cy="18" r="2.5"/><circle cx="19" cy="18" r="2.5"/><path d="M12 7.5v4M12 11.5 6.5 16M12 11.5l5.5 4.5"/>',
    whale: '<path d="M3 13h16a2 2 0 0 0 2-2c1 0 1.5-1 1.5-1s-1-.5-2-.2C20 8 19 8 19 8s-.5 1.5-1 2H3c0 4 3 8 9 8 4 0 7-2 8-5"/><path d="M6 10V7h3v3M9 10V7h3v3M12 10V7h3v3M9 7V4h3v3"/>',
    globe: '<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18"/>',
    grid: '<rect x="3" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="3" width="7" height="7" rx="1.5"/><rect x="3" y="14" width="7" height="7" rx="1.5"/><rect x="14" y="14" width="7" height="7" rx="1.5"/>',
    activity: '<path d="M3 12h4l3-8 4 16 3-8h4"/>',
    bell: '<path d="M6 8a6 6 0 1 1 12 0c0 7 3 9 3 9H3s3-2 3-9M10 21h4"/>',
    shield: '<path d="M12 3 4 6v6c0 5 3.5 8 8 9 4.5-1 8-4 8-9V6z"/>',
    users: '<circle cx="9" cy="8" r="3.5"/><path d="M2.5 20a6.5 6.5 0 0 1 13 0M16 4.5a3.5 3.5 0 0 1 0 7M18 14a6 6 0 0 1 3.5 6"/>',
    key: '<circle cx="7.5" cy="15.5" r="4.5"/><path d="m10.7 12.3 9.3-9.3M17 6l3 3M14.5 8.5l2 2"/>',
    cog: '<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.6 1.6 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.6 1.6 0 0 0-2.7 1.1V21a2 2 0 0 1-4 0v-.1a1.6 1.6 0 0 0-2.7-1.1l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1A1.6 1.6 0 0 0 3.6 14H3a2 2 0 0 1 0-4h.1A1.6 1.6 0 0 0 4.6 7.3l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.6 1.6 0 0 0 1.8.3H9a1.6 1.6 0 0 0 1-1.5V3a2 2 0 0 1 4 0v.1a1.6 1.6 0 0 0 2.7 1.1l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.6 1.6 0 0 0-.3 1.8V9a1.6 1.6 0 0 0 1.5 1H21a2 2 0 0 1 0 4h-.1a1.6 1.6 0 0 0-1.5 1z"/>',
    search: '<circle cx="11" cy="11" r="7"/><path d="m20 20-3.5-3.5"/>',
    plus: '<path d="M12 5v14M5 12h14"/>',
    widen: '<path d="M15 4h5v5M9 20H4v-5M20 4l-6 6M4 20l6-6"/>',
    narrow: '<path d="M14 4v6h6M10 20v-6H4M14 10l6-6M10 14l-6 6"/>',
    cpu: '<rect x="6" y="6" width="12" height="12" rx="2"/><path d="M9 2v4M15 2v4M9 18v4M15 18v4M2 9h4M2 15h4M18 9h4M18 15h4"/>',
    power: '<path d="M12 3v9"/><path d="M6.3 7.5a8 8 0 1 0 11.4 0"/>',
    user: '<circle cx="12" cy="8" r="4"/><path d="M4 21a8 8 0 0 1 16 0"/>',
    play: '<path d="M7 4v16l13-8z"/>',
    pause: '<path d="M8 5v14M16 5v14"/>',
    stop: '<rect x="6" y="6" width="12" height="12" rx="1.5"/>',
    restart: '<path d="M3 12a9 9 0 0 1 15.5-6.2L21 8M21 3v5h-5M21 12a9 9 0 0 1-15.5 6.2L3 16M3 21v-5h5"/>',
    terminal: '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="m7 9 3 3-3 3M13 15h4"/>',
    file: '<path d="M14 3H6a1 1 0 0 0-1 1v16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1V8z"/><path d="M14 3v5h5"/>',
    logs: '<path d="M4 6h16M4 10h10M4 14h16M4 18h8"/>',
    right: '<path d="m9 6 6 6-6 6"/>',
    left: '<path d="m15 6-6 6 6 6"/>',
    down: '<path d="m6 9 6 6 6-6"/>',
    x: '<path d="M18 6 6 18M6 6l12 12"/>',
    check: '<path d="m5 12 5 5L20 7"/>',
    minus: '<path d="M6 12h12"/>',
    alert: '<path d="M10.3 3.9 1.8 18a2 2 0 0 0 1.7 3h17a2 2 0 0 0 1.7-3L13.7 3.9a2 2 0 0 0-3.4 0zM12 9v4M12 17h.01"/>',
    info: '<circle cx="12" cy="12" r="9"/><path d="M12 16v-4M12 8h.01"/>',
    git: '<circle cx="6" cy="6" r="2.5"/><circle cx="6" cy="18" r="2.5"/><circle cx="18" cy="8" r="2.5"/><path d="M6 8.5v7M18 10.5c0 4-6 3-11 6"/>',
    ext: '<path d="M14 4h6v6M20 4l-9 9M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"/>',
    more: '<circle cx="5" cy="12" r="1"/><circle cx="12" cy="12" r="1"/><circle cx="19" cy="12" r="1"/>',
    trash: '<path d="M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3"/>',
    db: '<ellipse cx="12" cy="5" rx="8" ry="3"/><path d="M4 5v14c0 1.7 3.6 3 8 3s8-1.3 8-3V5M4 12c0 1.7 3.6 3 8 3s8-1.3 8-3"/>',
    win: '<path d="M3 5.5 10.5 4.5v7H3zM12 4.3 21 3v8.5h-9zM3 12.5h7.5v7L3 18.5zM12 12.5h9V21l-9-1.3z"/>',
    linux: '<path d="M4 17 10 11 4 5"/><path d="M12 19h8"/>',
    daemon: '<circle cx="12" cy="12" r="3"/><path d="M12 2v3M12 19v3M2 12h3M19 12h3M4.9 4.9l2.1 2.1M17 17l2.1 2.1M4.9 19.1 7 17M17 7l2.1-2.1"/>',
    stack: '<rect x="3" y="3" width="18" height="5" rx="1.5"/><rect x="3" y="10" width="18" height="5" rx="1.5"/><rect x="3" y="17" width="18" height="4" rx="1.5"/>',
    lock: '<rect x="4" y="11" width="16" height="10" rx="2"/><path d="M8 11V7a4 4 0 0 1 8 0v4"/>',
    copy: '<rect x="9" y="9" width="12" height="12" rx="2"/><path d="M5 15V5a2 2 0 0 1 2-2h10"/>',
    eye: '<path d="M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7S2 12 2 12z"/><circle cx="12" cy="12" r="3"/>',
    zap: '<path d="M13 2 4 14h7l-1 8 9-12h-7z"/>',
    moon: '<path d="M21 12.8A9 9 0 1 1 11.2 3a7 7 0 0 0 9.8 9.8z"/>',
    out: '<path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4M16 17l5-5-5-5M21 12H9"/>',
    rocket: '<path d="M5 15c-1.5 1.5-2 5-2 5s3.5-.5 5-2M9 15l-3-3c1-4 5-9 13-9 0 8-5 12-9 13z"/><circle cx="15" cy="9" r="1.5"/>',
    clock: '<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/>',
    upload: '<path d="M12 16V4M7 9l5-5 5 5M4 17v3h16v-3"/>',
    download: '<path d="M12 4v12M7 11l5 5 5-5M4 17v3h16v-3"/>',
    filter: '<path d="M3 5h18l-7 8v6l-4 2v-8z"/>',
    sliders: '<path d="M4 6h10M18 6h2M4 12h4M12 12h8M4 18h12M20 18h0"/><circle cx="16" cy="6" r="2"/><circle cx="10" cy="12" r="2"/><circle cx="18" cy="18" r="2"/>',
    columns: '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M9 4v16M15 4v16"/>',
    scale: '<path d="M4 20h16M7 16V8M12 16V4M17 16v-6"/>',
    swap: '<path d="M7 4 3 8l4 4M3 8h14M17 20l4-4-4-4M21 16H7"/>',
    hdd: '<path d="M22 12H2M5.5 5h13L22 12v6a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2v-6z"/><path d="M6 16h.01M10 16h.01"/>',
    net: '<rect x="9" y="2" width="6" height="6" rx="1"/><rect x="2" y="16" width="6" height="6" rx="1"/><rect x="16" y="16" width="6" height="6" rx="1"/><path d="M12 8v4M5 16v-4h14v4"/>',
    image: '<rect x="3" y="3" width="18" height="18" rx="2"/><circle cx="9" cy="9" r="2"/><path d="m21 15-5-5L5 21"/>',
    sparkles: '<path d="M12 3v4M12 17v4M3 12h4M17 12h4M6 6l2 2M16 16l2 2M6 18l2-2M16 8l2-2"/>',
    grip: '<circle cx="9" cy="6" r="1.4" fill="currentColor" stroke="none"/><circle cx="15" cy="6" r="1.4" fill="currentColor" stroke="none"/><circle cx="9" cy="12" r="1.4" fill="currentColor" stroke="none"/><circle cx="15" cy="12" r="1.4" fill="currentColor" stroke="none"/><circle cx="9" cy="18" r="1.4" fill="currentColor" stroke="none"/><circle cx="15" cy="18" r="1.4" fill="currentColor" stroke="none"/>',
    menu: '<path d="M4 6h16M4 12h16M4 18h16"/>',
    tag: '<path d="M3 12V4a1 1 0 0 1 1-1h8l9 9-9 9z"/><circle cx="7.5" cy="7.5" r="1.5"/>',
    link: '<path d="M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1"/>',
    book: '<path d="M4 4h6a3 3 0 0 1 3 3v13a2 2 0 0 0-2-2H4zM20 4h-6a3 3 0 0 0-3 3"/><path d="M20 4v14h-7"/>',
  };
  const ic = (n, cls = "") => `<svg class="i ${cls}" viewBox="0 0 24 24" aria-hidden="true">${P[n] || P.box}</svg>`;
  const esc = (s) => String(s ?? "").replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]));
  const qs = (k) => new URLSearchParams(location.search).get(k);
  const ago = (t) => {
    if (!t) return "never";
    const m = Math.round((Date.now() - t) / 60000);
    if (m < 1) return "just now";
    if (m < 60) return `${m}m ago`;
    if (m < 1440) return `${Math.round(m / 60)}h ago`;
    return `${Math.round(m / 1440)}d ago`;
  };
  const mb = (v) => (v >= 1024 ? `${(v / 1024).toFixed(1)} GB` : `${v} MB`);
  const isPhone = () => matchMedia("(max-width: 760px)").matches;

  // One status vocabulary: a colour means the same thing on every page
  const TONE = {
    running: "ok", online: "ok", healthy: "ok", success: "ok", valid: "ok", allowed: "ok", ok: "ok", resolved: "ok", active: "ok", reachable: "ok", up: "ok",
    degraded: "warn", warning: "warn", queued: "warn", pending: "warn", acknowledged: "warn", starting: "warn", rolled_back: "warn", mismatch: "warn", invited: "warn", partial: "warn",
    failed: "bad", offline: "bad", unhealthy: "bad", critical: "bad", denied: "bad", expired: "bad", open: "bad", "auth failed": "bad", blocked: "bad", unreachable: "bad",
    deploying: "acc", info: "acc",
  };
  const badge = (s, label) => {
    const t = TONE[s] ?? "";
    return `<span class="badge ${t ? "b-" + t : ""} ${s === "deploying" ? "pulse" : ""}"><span class="d"></span>${esc(label ?? String(s).replace("_", " "))}</span>`;
  };
  const KIND = {
    container: { label: "Container", icon: "box", cls: "b-acc", place: "group" },
    stack: { label: "Compose stack", icon: "stack", cls: "b-vio", place: "group" },
    daemon: { label: "Linux daemon", icon: "daemon", cls: "b-teal", place: "node" },
    winsvc: { label: "Windows service", icon: "win", cls: "b-ind", place: "node" },
  };
  const kind = (k) => `<span class="badge ${KIND[k].cls}">${ic(KIND[k].icon)}${KIND[k].label}</span>`;
  const modeBadge = (m) => (m === "swarm" ? `<span class="badge b-acc">${ic("whale")}Swarm</span>` : `<span class="badge b-teal">${ic("server")}Native</span>`);
  const tile = (txt, color, icon) => `<div class="tile" style="--c:${color}">${icon ? ic(icon) : esc(txt)}</div>`;
  const bar = (pct) => `<div class="meter"><div class="bar ${pct > 85 ? "b" : pct > 70 ? "w" : ""}"><i style="width:${pct}%"></i></div><span>${pct}%</span></div>`;
  const spark = (vals, color = "var(--accent)", w = 120, h = 32) => {
    const mx = Math.max(...vals, 1);
    const pts = vals.map((v, i) => `${(i / (vals.length - 1)) * w},${h - (v / mx) * (h - 4) - 2}`).join(" ");
    return `<svg class="spark" viewBox="0 0 ${w} ${h}" preserveAspectRatio="none" style="height:${h}px"><polyline points="0,${h} ${pts} ${w},${h}" fill="${color}" fill-opacity=".12" stroke="none"/><polyline points="${pts}" fill="none" stroke="${color}" stroke-width="1.6" vector-effect="non-scaling-stroke"/></svg>`;
  };
  const series = (n, base, jitter, seed = 1) => {
    let x = seed;
    return Array.from({ length: n }, (_, i) => {
      x = (x * 9301 + 49297) % 233280;
      return Math.max(0, Math.round(base + Math.sin(i / 3) * jitter * 0.5 + (x / 233280 - 0.5) * jitter));
    });
  };
  const chart = (vals, { color = "var(--accent)", h = 150, unit = "%" } = {}) => {
    if (unit === "%") vals = vals.map((v) => Math.min(v, 100));
    const w = 600, mx = Math.max(...vals) * 1.15 || 1;
    const pts = vals.map((v, i) => `${(i / (vals.length - 1)) * w},${h - (v / mx) * h}`).join(" ");
    const grid = [0.25, 0.5, 0.75].map((g) => `<line x1="0" x2="${w}" y1="${h * g}" y2="${h * g}" stroke="var(--line)" stroke-dasharray="3 4" vector-effect="non-scaling-stroke"/>`).join("");
    return `<svg viewBox="0 0 ${w} ${h}" preserveAspectRatio="none" style="width:100%;height:${h}px;display:block">${grid}<polyline points="0,${h} ${pts} ${w},${h}" fill="${color}" fill-opacity=".1"/><polyline points="${pts}" fill="none" stroke="${color}" stroke-width="2" vector-effect="non-scaling-stroke"/></svg><div class="row xs faint" style="justify-content:space-between;margin-top:4px"><span>60m ago</span><span>peak ${Math.max(...vals)}${unit}</span><span>now</span></div>`;
  };

  /* Info tips: info(title, html) returns a small (i) button; clicking it opens a guide popover. */
  const TIPS = [];
  const info = (title, html) => `<button type="button" class="info" data-tip="${TIPS.push({ title, html }) - 1}" aria-label="About ${esc(title)}">${ic("info")}</button>`;

  const card = (title, body, { right = "", pad = true, icon, tip } = {}) => `<section class="card">${title ? `<div class="hd">${icon ? `<span class="hd-ic">${ic(icon)}</span>` : ""}<h2>${title}</h2>${tip ? info(tip[0], tip[1]) : ""}<div class="r">${right}</div></div>` : ""}<div class="${pad ? "bd" : "bd0"}">${body}</div></section>`;
  /* KPI illustrations: each tells the number's story at a glance */
  const TC = { ok: "var(--ok)", warn: "var(--warn)", bad: "var(--bad)", acc: "var(--accent)", acc2: "var(--accent-2)", vio: "var(--violet)", teal: "var(--teal)", ind: "var(--indigo)", or: "var(--orange)", mute: "var(--line-strong)" };
  const col = (c) => TC[c] || c;
  // Ring: part of a whole (e.g. running of total)
  const ring = (part, total, color = "ok") => {
    const r = 22, c = 2 * Math.PI * r, f = total ? Math.min(1, part / total) : 0;
    return `<svg class="kv-ring" viewBox="0 0 56 56" aria-hidden="true"><circle cx="28" cy="28" r="${r}" fill="none" stroke="var(--panel-2)" stroke-width="6"/><circle cx="28" cy="28" r="${r}" fill="none" stroke="${col(color)}" stroke-width="6" stroke-linecap="round" stroke-dasharray="${c * f} ${c}" transform="rotate(-90 28 28)"/><text x="28" y="32" text-anchor="middle" font-size="11" font-weight="700" fill="var(--fg)">${Math.round(f * 100)}%</text></svg>`;
  };
  /* Mini chart widgets (ApexCharts-style sparklines): area, step or bars, with a hover crosshair,
     marker and a compact tooltip. Every chart carries a caption naming the metric and window. */
  const TIMES24 = (n) => Array.from({ length: n }, (_, i) => { const d = new Date(Date.now() - (n - 1 - i) * (86400000 / n)); return d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", hour12: false }); });
  const DAYS7 = () => Array.from({ length: 7 }, (_, i) => new Date(Date.now() - (6 - i) * 86400000).toLocaleDateString([], { weekday: "short", day: "numeric" }));
  let mcId = 0;
  const mini = ({ vals, labels, unit = "", type = "area", color = "acc", cap = "", colors = [], tips = [], max }) => {
    const id = "mc" + mcId++;
    const L = labels || TIMES24(vals.length);
    const data = `data-v="${vals.join(",")}" data-l="${esc(L.join("|"))}" data-u="${esc(unit)}" data-t="${esc(tips.join("|"))}"`;
    const c = col(color);
    if (type === "bar") {
      const mx = max || Math.max(...vals, 1);
      return `<div class="mc mc-bar" ${data}><div class="mc-plot"><div class="kv-bars">${vals.map((v, i) => `<i data-i="${i}" style="height:${Math.max(6, (v / mx) * 100)}%;background:${col(colors[i] || color)}"></i>`).join("")}</div></div>${cap ? `<div class="mc-cap">${cap}</div>` : ""}</div>`;
    }
    const W = 120, H = 40, mx = (max || Math.max(...vals, 1)) * 1.1, mn = 0;
    const X = (i) => (i / (vals.length - 1)) * W, Y = (v) => H - ((v - mn) / (mx - mn)) * (H - 3) - 1.5;
    let d = `M${X(0)},${Y(vals[0])}`;
    if (type === "step") vals.forEach((v, i) => { if (i) d += ` H${X(i)} V${Y(v)}`; });
    else for (let i = 1; i < vals.length; i++) { const x0 = X(i - 1), x1 = X(i), xm = (x0 + x1) / 2; d += ` C${xm},${Y(vals[i - 1])} ${xm},${Y(vals[i])} ${x1},${Y(vals[i])}`; }
    return `<div class="mc" ${data} style="--mc:${c}"><div class="mc-plot"><svg viewBox="0 0 ${W} ${H}" preserveAspectRatio="none" aria-hidden="true"><defs><linearGradient id="${id}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${c}" stop-opacity=".35"/><stop offset="1" stop-color="${c}" stop-opacity="0"/></linearGradient></defs><path d="${d} L${W},${H} L0,${H} Z" fill="url(#${id})"/><path d="${d}" fill="none" stroke="${c}" stroke-width="1.8" stroke-linejoin="round" stroke-linecap="round" vector-effect="non-scaling-stroke"/></svg><span class="mc-x"></span><span class="mc-dot"></span></div>${cap ? `<div class="mc-cap">${cap}</div>` : ""}</div>`;
  };
  // Hover: one tooltip element for all mini charts
  let mtip = null;
  const showTip = (el, i, x, y) => {
    const v = el.dataset.v.split(",").map(Number), l = el.dataset.l.split("|"), t = el.dataset.t ? el.dataset.t.split("|") : [];
    if (!mtip) { mtip = document.createElement("div"); mtip.className = "mtip"; document.body.appendChild(mtip); }
    mtip.innerHTML = `<span class="mt-l">${esc(l[i] || "")}</span><b>${v[i].toLocaleString()}${esc(el.dataset.u)}</b>${t[i] ? `<span class="mt-x">${esc(t[i])}</span>` : ""}`;
    mtip.style.display = "flex";
    const r = mtip.getBoundingClientRect();
    mtip.style.left = Math.min(innerWidth - r.width - 6, Math.max(6, x - r.width / 2)) + "px";
    mtip.style.top = y - r.height - 10 + "px";
  };
  document.addEventListener("mousemove", (e) => {
    const el = e.target.closest && e.target.closest(".mc");
    document.querySelectorAll(".mc.hov").forEach((m) => m !== el && m.classList.remove("hov"));
    if (!el) { if (mtip) mtip.style.display = "none"; return; }
    const plot = el.querySelector(".mc-plot").getBoundingClientRect();
    const vals = el.dataset.v.split(",").map(Number);
    const i = Math.max(0, Math.min(vals.length - 1, Math.round(((e.clientX - plot.left) / plot.width) * (vals.length - (el.classList.contains("mc-bar") ? 0 : 1)) - (el.classList.contains("mc-bar") ? 0.5 : 0))));
    el.classList.add("hov");
    if (el.classList.contains("mc-bar")) {
      el.querySelectorAll("i").forEach((b, k) => b.classList.toggle("on", k === i));
      const b = el.querySelectorAll("i")[i].getBoundingClientRect();
      showTip(el, i, b.left + b.width / 2, b.top);
      return;
    }
    const mx = Math.max(...vals, 1) * 1.1, xp = (i / (vals.length - 1)) * 100, yp = 100 - (vals[i] / mx) * 92.5 - 3.75;
    el.querySelector(".mc-x").style.left = xp + "%";
    const dot = el.querySelector(".mc-dot");
    dot.style.left = xp + "%";
    dot.style.top = yp + "%";
    showTip(el, i, plot.left + (xp / 100) * plot.width, plot.top + (yp / 100) * plot.height);
  });
  // Older helper kept for callers: bars with per-bar colours
  const minibars = (vals, colors = [], opts = {}) => mini({ vals, colors, type: "bar", labels: opts.labels || DAYS7().slice(-vals.length), unit: opts.unit || "", cap: opts.cap || "", tips: opts.tips || [] });
  // Segmented bar + legend: how the total breaks down
  const segbar = (parts) => {
    const t = parts.reduce((a, p) => a + p.v, 0) || 1;
    return `<div class="kv-seg" aria-hidden="true"><div class="sb">${parts.map((p) => `<i style="flex:${p.v};background:${col(p.c)}"></i>`).join("")}</div><div class="lg">${parts.map((p) => `<span><b style="background:${col(p.c)}"></b>${p.l} ${p.v}</span>`).join("")}</div></div>`;
  };
  // Dot grid: small counts you can literally count (e.g. replicas, nodes)
  const dots = (items) => `<div class="kv-dots" aria-hidden="true">${items.map((c) => `<i style="background:${col(c)}"></i>`).join("")}</div>`;
  const viz = { ring, minibars, segbar, dots, mini, DAYS7, TIMES24 };
  const kpi = (label, value, sub, icon, tone, art) => {
    const seed = String(label).split("").reduce((a, c) => a + c.charCodeAt(0), 0);
    const pic = art || mini({ vals: series(24, 12, 8, seed), color: tone === "bad" ? "bad" : tone === "warn" ? "warn" : "acc", cap: `${esc(String(label).replace(/<[^>]+>/g, ""))} · 24h` });
    const wide = art && art.includes("kv-seg");
    return `<div class="card kpi ${tone ? "k-" + tone : ""} ${wide ? "kpi-wide" : ""}"><div class="k-txt"><div class="l">${icon ? `<span class="k-ic">${ic(icon)}</span>` : ""}${label}</div><div class="v">${value}</div><div class="s">${sub || "&nbsp;"}</div></div><div class="k-art">${pic}</div></div>`;
  };
  const empty = (icon, title, text, action = "") => `<div class="empty"><div class="tile" style="--c:var(--accent)">${ic(icon)}</div><b>${title}</b><p class="sm">${text}</p>${action}</div>`;
  const hint = (text, tone = "", icon = "sparkles") => `<div class="hint ${tone}">${ic(icon)}<div class="grow">${text}</div></div>`;

  /* Popover anchored to an element; one open at a time; closes on outside click or Esc. */
  let openPop = null;
  function popover(anchor, html, { width = 300, cls = "" } = {}) {
    closePop();
    const p = document.createElement("div");
    p.className = `pop ${cls}`;
    p.style.width = Math.min(width, document.documentElement.clientWidth - 16) + "px";
    p.innerHTML = html;
    document.body.appendChild(p);
    const r = anchor.getBoundingClientRect();
    let left = r.left + scrollX;
    const vw = document.documentElement.clientWidth; // excludes the scrollbar, unlike innerWidth
    if (left + p.offsetWidth > vw - 8) left = vw - p.offsetWidth - 8 + scrollX;
    // Opens on the side with room, and never taller than it: the body scrolls
    const below = innerHeight - r.bottom - 14, above = r.top - 14;
    const up = p.offsetHeight > below && above > below;
    p.style.maxHeight = Math.max(120, Math.min(p.offsetHeight, up ? above : below)) + "px";
    const top = (up ? r.top - p.offsetHeight - 6 : r.bottom + 6) + scrollY;
    p.style.left = Math.max(8, left) + "px";
    p.style.top = top + "px";
    openPop = { p, anchor };
    return p;
  }
  function closePop() {
    if (openPop) { openPop.p.remove(); openPop = null; }
  }
  document.addEventListener("mousedown", (e) => {
    if (openPop && !openPop.p.contains(e.target) && !openPop.anchor.contains(e.target)) closePop();
  });

  /* ---------- Data table ----------
     cfg: rows, cols[{h, r, sort, w, hide, label}], text(row), quick{get,label}, facets[{label,get}], tree{label, groups, get(row)->[groupId, leafId?]},
     pageSize, actions, noun, placeholder, onRow, sort. Older keys chips/selects still work. */
  function table(el, cfg) {
    const host = typeof el === "string" ? document.querySelector(el) : el;
    // Bind to an own wrapper so re-rendering into the same host never stacks handlers
    host.innerHTML = "<div></div>";
    const root = host.firstElementChild;
    const quick = cfg.quick || cfg.chips;
    const facets = cfg.facets || cfg.selects || [];
    const cols = cfg.cols.map((c, i) => ({ ...c, i, on: !c.hide }));
    const st = { q: "", quick: "all", f: facets.map(() => new Set()), tree: null, sort: cfg.sort ?? null, dir: 1, page: 0, size: cfg.pageSize || (cfg.groupBy ? 25 : 10), dense: false, grouped: !!cfg.groupBy, collapsed: new Set(), order: cfg.cols.map((_, i) => i) };
    const quickVals = quick ? [...new Set(cfg.rows.map(quick.get))] : [];
    const lab = (v) => (quick && quick.label ? quick.label(v) : String(v).replace("_", " "));

    root.innerHTML = `<section class="card dt">
      <div class="fbar">
        <label class="fsearch">${ic("search")}<input placeholder="${cfg.placeholder || "Search…"}" data-q aria-label="Search"><span class="kbd">/</span></label>
        ${quick ? `<div class="qwrap"><div class="qseg" data-quick role="group" aria-label="Status"></div></div>` : ""}
        <div class="ftools">
          ${cfg.tree ? `<div data-treeslot class="treeslot"></div>` : ""}
          ${facets.length ? `<button type="button" class="fbtn" data-filters title="Filters">${ic("sliders")}<span>Filters</span><b class="fcount" hidden></b></button>` : ""}
          ${cfg.groupBy ? `<button type="button" class="fbtn ico" data-gall title="Expand or collapse all groups" aria-label="Expand or collapse all groups">${ic("layers")}</button>` : ""}
          <button type="button" class="fbtn" data-view title="View: layout, density, columns">${ic("columns")}<span>View</span></button>
          ${cfg.actions ? `<div class="factions">${cfg.actions}</div>` : ""}
        </div>
      </div>
      <div class="tokens" data-tokens hidden></div>
      <div class="tscroll"><table class="t"><thead></thead><tbody></tbody></table></div>
      <div class="pager" data-pager></div></section>`;
    const tb = root.querySelector("tbody"), th = root.querySelector("thead");
    if (cfg.tree) {
      treeSelect(root.querySelector("[data-treeslot]"), { label: cfg.tree.label, groups: cfg.tree.groups, onChange: (sel) => { st.tree = sel; st.page = 0; draw(); } });
    }

    const filtered = () => {
      let rows = cfg.rows.filter((r) => {
        if (st.q && !cfg.text(r).toLowerCase().includes(st.q)) return false;
        if (st.quick !== "all" && quick.get(r) !== st.quick) return false;
        if (st.tree && (st.tree.groups.length || st.tree.leaves.length)) {
          const [g, l] = cfg.tree.get(r);
          if (!st.tree.groups.includes(g) && !st.tree.leaves.some((x) => x.group === g && (!l || x.leaf === l))) return false;
        }
        return facets.every((f, i) => !st.f[i].size || st.f[i].has(String(f.get(r))));
      });
      const sc = st.sort !== null && cols[st.sort] && cols[st.sort].sort;
      if (sc) rows = [...rows].sort((a, b) => (sc(a) > sc(b) ? 1 : sc(a) < sc(b) ? -1 : 0) * st.dir);

      // Nested view: keep each group contiguous; the column sort applies inside a group
      if (cfg.groupBy && st.grouped) {
        const key = (r) => cfg.groupBy.map((g) => String(g.get(r))).join("\u0001");
        rows = rows.map((r, i) => [r, i]).sort((a, b) => key(a[0]).localeCompare(key(b[0])) || a[1] - b[1]).map((x) => x[0]);
      }
      return rows;
    };

    const draw = () => {
      const rows = filtered();
      const nested = !!(cfg.groupBy && st.grouped);

      // Page boundaries. Flat: fixed size. Nested: pack whole innermost groups (e.g. environments)
      // up to the page size, so a group never splits; a group larger than a page gets its own pages.
      const bounds = [];
      if (nested) {
        const gkey = (r) => cfg.groupBy.map((g) => String(g.get(r))).join("\u0001");
        const blocks = [];
        rows.forEach((r, i) => { const k = gkey(r); if (!blocks.length || blocks[blocks.length - 1].k !== k) blocks.push({ k, s: i, e: i + 1 }); else blocks[blocks.length - 1].e = i + 1; });
        let cur = null;
        blocks.forEach((b) => {
          const n = b.e - b.s;
          if (n > st.size) {
            if (cur) { bounds.push(cur); cur = null; }
            for (let s = b.s; s < b.e; s += st.size) bounds.push([s, Math.min(b.e, s + st.size)]);
            return;
          }
          if (cur && cur[1] - cur[0] + n > st.size) { bounds.push(cur); cur = null; }
          cur = cur ? [cur[0], b.e] : [b.s, b.e];
        });
        if (cur) bounds.push(cur);
      } else for (let s = 0; s < rows.length; s += st.size) bounds.push([s, Math.min(rows.length, s + st.size)]);
      if (!bounds.length) bounds.push([0, 0]);
      const pages = bounds.length;
      st.page = Math.min(st.page, pages - 1);
      const [pFrom, pTo] = bounds[st.page];
      const slice = rows.slice(pFrom, pTo);
      // Groups already started on the previous page are marked "continued"
      const contKey = nested && pFrom > 0 ? cfg.groupBy.map((g) => String(g.get(rows[pFrom - 1]))) : null;
      const vis = (cfg.groupBy && st.grouped ? cols.map((c) => c.i) : st.order).map((i) => cols[i]).filter((c) => c.on);
      root.querySelector("table").classList.toggle("dense", st.dense);
      th.innerHTML = `<tr>${vis.map((c) => `<th data-c="${c.i}" class="${c.sort ? "sortable" : ""} ${st.sort === c.i ? "sorted" : ""}" style="${c.w ? `width:${c.w}` : ""}">${c.h}${c.sort ? `<span class="sarr">${st.sort === c.i ? (st.dir > 0 ? "↑" : "↓") : "↕"}</span>` : ""}</th>`).join("")}</tr>`;
      const leaf = (r, d) => `<tr class="${cfg.onRow ? "click" : ""} ${d ? "in" : ""}" style="--d:${d}" data-i="${cfg.rows.indexOf(r)}">${vis.map((c) => `<td data-label="${esc(c.label || String(c.h).replace(/<[^>]+>/g, ""))}">${c.r(r)}</td>`).join("")}</tr>`;
      let body = "";
      if (cfg.groupBy && st.grouped) {
        // Nested table: a header row per level (e.g. project, then environment), collapsible
        const gb = cfg.groupBy;
        let prev = [];
        slice.forEach((r) => {
          const keys = gb.map((g) => String(g.get(r)));
          const hiddenAt = (d) => keys.slice(0, d).some((_, j) => st.collapsed.has(keys.slice(0, j + 1).join("\u0001")));
          keys.forEach((k, d) => {
            if (prev[d] === k && prev.slice(0, d).join() === keys.slice(0, d).join()) return;
            prev = keys.slice(0, d + 1);
            if (hiddenAt(d)) return;
            const path = keys.slice(0, d + 1).join("\u0001");
            const members = rows.filter((x) => gb.slice(0, d + 1).every((g, j) => String(g.get(x)) === keys[j]));
            const shut = st.collapsed.has(path);
            const cont = contKey && keys.slice(0, d + 1).every((x, j) => x === contKey[j]);
            body += `<tr class="gh d${d}"><td colspan="${vis.length}"><button type="button" class="ghb" style="--d:${d}" data-gk="${esc(path)}" aria-expanded="${!shut}">${ic(shut ? "right" : "down")}${gb[d].render(k, members)}<span class="gcount">${members.length}</span>${cont ? `<span class="gcont">continued</span>` : ""}${gb[d].aside ? `<span class="gaside">${gb[d].aside(k, members)}</span>` : ""}</button></td></tr>`;
          });
          if (!hiddenAt(gb.length)) body += leaf(r, gb.length);
        });
      } else body = slice.map((r) => leaf(r, 0)).join("");
      tb.innerHTML = slice.length ? body : `<tr class="none"><td colspan="${vis.length}">${empty("filter", "Nothing matches", "Change the search or clear the filters.", `<button class="btn sm" data-clear>Clear filters</button>`)}</td></tr>`;

      // Quick status filter with counts
      if (quick) {
        root.querySelector("[data-quick]").innerHTML = ["all", ...quickVals].map((v) => `<button type="button" class="${st.quick === v ? "on" : ""}" data-qv="${esc(v)}">${v === "all" ? "All" : `<span class="dot t-${TONE[v] || "none"}"></span>${esc(lab(v))}`}<span class="c">${v === "all" ? cfg.rows.length : cfg.rows.filter((r) => quick.get(r) === v).length}</span></button>`).join("");
      }

      // Active filter tokens
      const toks = [];
      facets.forEach((f, i) => st.f[i].forEach((v) => toks.push(`<span class="tok"><span class="faint">${esc(f.label)}</span> ${esc(v)}<button type="button" data-untok="${i}|${esc(v)}" aria-label="Remove">${ic("x")}</button></span>`)));
      if (st.q) toks.unshift(`<span class="tok"><span class="faint">Text</span> “${esc(st.q)}”<button type="button" data-unq aria-label="Remove">${ic("x")}</button></span>`);
      const tk = root.querySelector("[data-tokens]");
      tk.hidden = !toks.length;
      tk.innerHTML = `${toks.join("")}<button type="button" class="linkbtn" data-clear>Clear all</button><span class="grow"></span><span class="faint sm">${rows.length} match</span>`;
      const fc = root.querySelector(".fcount");
      if (fc) { const n = st.f.reduce((a, s) => a + s.size, 0); fc.hidden = !n; fc.textContent = n; }

      // Pager
      const from = rows.length ? pFrom + 1 : 0, to = pTo;
      const onPage = nested ? [...new Set(slice.map((r) => cfg.groupBy.map((g) => String(g.get(r))).join(" / ")))] : [];
      const nums = [];
      for (let p = 0; p < pages; p++) if (p === 0 || p === pages - 1 || Math.abs(p - st.page) <= 1) nums.push(p); else if (nums[nums.length - 1] !== "…") nums.push("…");
      root.querySelector("[data-pager]").innerHTML = `<span class="muted sm"><b>${from}–${to}</b> of ${rows.length} ${cfg.noun || "items"}${rows.length !== cfg.rows.length ? ` <span class="faint">(${cfg.rows.length} total)</span>` : ""}${nested && onPage.length ? ` <span class="pgroups" title="${esc(onPage.join("\n"))}">· ${onPage.length} ${esc(cfg.groupBy[cfg.groupBy.length - 1].label.toLowerCase())}${onPage.length > 1 ? "s" : ""} on this page</span>` : ""}</span><span class="grow"></span>
        <label class="psize sm muted" title="${nested ? "Pages hold whole groups, up to this many rows" : ""}">${nested ? "Up to" : "Rows"} <select class="input fsel" data-size>${[10, 25, 50].map((n) => `<option ${n === st.size ? "selected" : ""}>${n}</option>`).join("")}</select></label>
        <div class="pnums"><button type="button" class="pbtn" data-pg="${st.page - 1}" ${st.page === 0 ? "disabled" : ""} aria-label="Previous">${ic("left")}</button>${nums.map((p) => (p === "…" ? `<span class="faint">…</span>` : `<button type="button" class="pbtn ${p === st.page ? "on" : ""}" data-pg="${p}">${p + 1}</button>`)).join("")}<button type="button" class="pbtn" data-pg="${st.page + 1}" ${st.page >= pages - 1 ? "disabled" : ""} aria-label="Next">${ic("right")}</button></div>`;
    };

    const filtersPop = (btn) => {
      const p = popover(btn, `<div class="pop-h"><b>Filters</b><span class="grow"></span><button type="button" class="linkbtn" data-fclear>Reset</button></div><div class="pop-b">${facets.map((f, i) => { const vals = [...new Set(cfg.rows.map((r) => String(f.get(r))))].filter((v) => v && v !== "undefined" && v !== "null").sort(); return `<div class="facet"><div class="facet-h">${esc(f.label)}</div>${vals.map((v) => `<label class="cbx"><input type="checkbox" data-fi="${i}" value="${esc(v)}" ${st.f[i].has(v) ? "checked" : ""}><span class="box">${ic("check")}</span><span class="grow trunc">${esc(v)}</span><span class="faint xs">${cfg.rows.filter((r) => String(f.get(r)) === v).length}</span></label>`).join("")}</div>`; }).join("")}</div>`, { width: 300 });
      p.addEventListener("change", (e) => { const i = +e.target.dataset.fi; e.target.checked ? st.f[i].add(e.target.value) : st.f[i].delete(e.target.value); st.page = 0; draw(); });
      p.querySelector("[data-fclear]").onclick = () => { st.f.forEach((s) => s.clear()); p.querySelectorAll("input").forEach((x) => (x.checked = false)); draw(); };
    };
    /* View menu: layout, density, and columns. Columns can be dragged into a new order only in Flat
       layout; the nested layout keeps the default order because its first column carries the tree. */
    const viewPop = (btn) => {
      const canDrag = () => !(cfg.groupBy && st.grouped);
      const colList = () => {
        const list = (canDrag() ? st.order : cols.map((c) => c.i)).map((i) => cols[i]).filter((c) => c.h);
        return `<div class="facet-h row">Columns<span class="grow"></span>${canDrag() && st.order.some((v, k) => v !== k) ? `<button type="button" class="linkbtn xs" data-ordreset>Reset order</button>` : ""}</div>
          ${canDrag() ? "" : `<div class="colnote">${ic("info")}Switch to <b>Flat</b> to reorder columns.</div>`}
          <div class="collist ${canDrag() ? "dragok" : ""}">${list.map((c) => `<div class="colrow" data-ci="${c.i}" ${canDrag() ? `draggable="true" tabindex="0" aria-label="${esc(String(c.h))}: drag, or Alt+arrow keys, to move"` : ""}>${canDrag() ? `<span class="grip" aria-hidden="true">${ic("grip")}</span>` : ""}<label class="cbx grow"><input type="checkbox" data-col="${c.i}" ${c.on ? "checked" : ""}><span class="box">${ic("check")}</span>${c.h}</label></div>`).join("")}</div>`;
      };
      const body = () => `<div class="pop-h"><b>View</b></div><div class="pop-b">${cfg.groupBy ? `<div class="facet"><div class="facet-h">Layout</div><div class="seg lay" style="width:100%"><button type="button" class="${st.grouped ? "on" : ""}" data-grp="1">${ic("layers")}<span>Nested</span></button><button type="button" class="${st.grouped ? "" : "on"}" data-grp="0">${ic("logs")}<span>Flat</span></button></div></div>` : ""}<div class="facet"><div class="facet-h">Density</div><div class="seg" style="width:100%"><button type="button" class="${st.dense ? "" : "on"}" data-dense="0" style="flex:1">Comfortable</button><button type="button" class="${st.dense ? "on" : ""}" data-dense="1" style="flex:1">Compact</button></div></div><div class="facet" data-cols>${colList()}</div></div>`;
      const p = popover(btn, body(), { width: 270 });
      const refreshCols = () => { p.querySelector("[data-cols]").innerHTML = colList(); };
      const move = (from, to) => {
        const a = st.order.indexOf(from);
        st.order.splice(a, 1);
        st.order.splice(to === null ? st.order.length : st.order.indexOf(to), 0, from);
        refreshCols();
        draw();
      };
      p.addEventListener("change", (e) => { if (e.target.dataset.col) { cols[+e.target.dataset.col].on = e.target.checked; draw(); } });
      p.addEventListener("click", (e) => {
        const d = e.target.closest("[data-dense]"), g = e.target.closest("[data-grp]");
        if (d) { st.dense = d.dataset.dense === "1"; p.querySelectorAll("[data-dense]").forEach((x) => x.classList.toggle("on", x === d)); draw(); }
        if (g) { st.grouped = g.dataset.grp === "1"; p.querySelectorAll("[data-grp]").forEach((x) => x.classList.toggle("on", x === g)); refreshCols(); draw(); }
        if (e.target.closest("[data-ordreset]")) { st.order = cols.map((c) => c.i); refreshCols(); draw(); }
      });

      // Drag and drop (mouse) with a drop indicator
      let dragging = null;
      p.addEventListener("dragstart", (e) => { const r = e.target.closest(".colrow[draggable]"); if (!r) return; dragging = +r.dataset.ci; r.classList.add("dragging"); e.dataTransfer.effectAllowed = "move"; e.dataTransfer.setData("text/plain", r.dataset.ci); });
      p.addEventListener("dragover", (e) => {
        const r = e.target.closest(".colrow[draggable]");
        if (dragging === null || !r) return;
        e.preventDefault();
        const after = e.clientY > r.getBoundingClientRect().top + r.offsetHeight / 2;
        p.querySelectorAll(".colrow").forEach((x) => x.classList.remove("drop-before", "drop-after"));
        r.classList.add(after ? "drop-after" : "drop-before");
      });
      p.addEventListener("drop", (e) => {
        const r = e.target.closest(".colrow[draggable]");
        if (dragging === null || !r) return;
        e.preventDefault();
        const after = r.classList.contains("drop-after");
        const list = st.order.filter((i) => cols[i].h);
        const target = +r.dataset.ci;
        if (target !== dragging) { const next = after ? list[list.indexOf(target) + 1] ?? null : target; move(dragging, next === dragging ? null : next); }
        dragging = null;
      });
      p.addEventListener("dragend", () => { dragging = null; p.querySelectorAll(".colrow").forEach((x) => x.classList.remove("dragging", "drop-before", "drop-after")); });

      // Keyboard: Alt+Up / Alt+Down moves the focused column
      p.addEventListener("keydown", (e) => {
        const r = e.target.closest(".colrow[draggable]");
        if (!r || !e.altKey || !["ArrowUp", "ArrowDown"].includes(e.key)) return;
        e.preventDefault();
        const ci = +r.dataset.ci, list = st.order.filter((i) => cols[i].h), k = list.indexOf(ci);
        const to = e.key === "ArrowUp" ? list[k - 1] : list[k + 2] ?? null;
        if (e.key === "ArrowUp" && k === 0) return;
        move(ci, to);
        p.querySelector(`.colrow[data-ci="${ci}"]`)?.focus();
      });
    };

    root.addEventListener("input", (e) => {
      if (e.target.matches("[data-q]")) { st.q = e.target.value.toLowerCase(); st.page = 0; draw(); }
    });
    root.addEventListener("change", (e) => {
      if (e.target.matches("[data-size]")) { st.size = +e.target.value; st.page = 0; draw(); }
    });
    root.addEventListener("click", (e) => {
      const t = e.target;
      const q = t.closest("[data-qv]"), h = t.closest("th[data-c]"), pg = t.closest("[data-pg]"), tr = t.closest("tr[data-i]");
      if (q) { st.quick = q.dataset.qv; st.page = 0; draw(); return; }
      const gk = t.closest("[data-gk]");
      if (gk) { st.collapsed.has(gk.dataset.gk) ? st.collapsed.delete(gk.dataset.gk) : st.collapsed.add(gk.dataset.gk); draw(); return; }
      if (t.closest("[data-gall]")) { st.collapsed.size ? st.collapsed.clear() : filtered().forEach((r) => cfg.groupBy.forEach((_, d) => st.collapsed.add(cfg.groupBy.slice(0, d + 1).map((g) => String(g.get(r))).join("\u0001")))); draw(); return; }
      if (h && cols[+h.dataset.c].sort) { const c = +h.dataset.c; st.dir = st.sort === c ? -st.dir : 1; st.sort = c; draw(); return; }
      if (pg && !pg.disabled) { st.page = +pg.dataset.pg; draw(); root.querySelector(".dt").scrollIntoView({ block: "nearest" }); return; }
      if (t.closest("[data-filters]")) { filtersPop(t.closest("[data-filters]")); return; }
      if (t.closest("[data-view]")) { viewPop(t.closest("[data-view]")); return; }
      const ut = t.closest("[data-untok]");
      if (ut) { const [i, v] = ut.dataset.untok.split("|"); st.f[+i].delete(v); draw(); return; }
      if (t.closest("[data-unq]")) { st.q = ""; root.querySelector("[data-q]").value = ""; draw(); return; }
      if (t.closest("[data-clear]")) { st.q = ""; st.quick = "all"; st.f.forEach((s) => s.clear()); root.querySelector("[data-q]").value = ""; draw(); return; }
      if (tr && cfg.onRow && !t.closest("button,a,input,select,label")) cfg.onRow(cfg.rows[+tr.dataset.i]);
    });
    draw();
    return { draw, state: st };
  }

  /* ---------- Nested multi-select (TreeMultiSelect) ----------
     groups: [{id, label, path:[{id,label}] (project, environment), children:[{id,label,badge}]}].
     Headers select/clear everything under them; groups are tri-state; leaves show when a group has 2+. */
  function treeSelect(el, { label = "Service", placeholder = "All", groups, onChange, value }) {
    const sel = value || { groups: [], leaves: [] };
    const expanded = new Set();
    const gState = (g) => (sel.groups.includes(g.id) ? "on" : sel.leaves.some((l) => l.group === g.id) ? "mixed" : "off");
    const under = (pid) => groups.filter((g) => (g.path || []).some((p) => p.id === pid));
    const hState = (pid) => { const s = under(pid).map(gState); return s.every((x) => x === "on") ? "on" : s.some((x) => x !== "off") ? "mixed" : "off"; };
    const toggleG = (g) => {
      const on = gState(g) === "on";
      sel.leaves = sel.leaves.filter((l) => l.group !== g.id);
      sel.groups = sel.groups.filter((x) => x !== g.id);
      if (!on) sel.groups.push(g.id);
    };
    const toggleLeaf = (g, leaf) => {
      if (sel.groups.includes(g.id)) { sel.groups = sel.groups.filter((x) => x !== g.id); g.children.filter((c) => c.id !== leaf).forEach((c) => sel.leaves.push({ group: g.id, leaf: c.id })); return; }
      const has = sel.leaves.find((l) => l.group === g.id && l.leaf === leaf);
      sel.leaves = has ? sel.leaves.filter((l) => l !== has) : [...sel.leaves, { group: g.id, leaf }];
      if (sel.leaves.filter((l) => l.group === g.id).length === g.children.length) { sel.leaves = sel.leaves.filter((l) => l.group !== g.id); sel.groups.push(g.id); }
    };
    const summary = () => {
      const n = sel.groups.length + new Set(sel.leaves.map((l) => l.group)).size;
      if (!n) return `<span class="muted">${placeholder}</span>`;
      const first = groups.find((g) => g.id === (sel.groups[0] || sel.leaves[0].group));
      return `<span class="trunc">${esc(first.title || first.label)}</span>${n > 1 ? `<span class="badge b-acc">+${n - 1}</span>` : ""}`;
    };
    el.innerHTML = `<button type="button" class="tsel" aria-expanded="false"><span class="faint">${esc(label)}</span>${summary()}${ic("down", "faint")}</button>`;
    const trig = el.querySelector(".tsel");
    const box = (s) => `<span class="box ${s}">${s === "on" ? ic("check") : s === "mixed" ? ic("minus") : ""}</span>`;
    const render = (p, q = "") => {
      const m = (g) => !q || (g.label + " " + (g.path || []).map((x) => x.label).join(" ") + " " + g.children.map((c) => c.label).join(" ")).toLowerCase().includes(q);
      let last = [];
      const list = groups.filter(m).map((g) => {
        let head = "";
        (g.path || []).forEach((sec, d) => {
          if (last[d] !== sec.id) { head += `<div class="tr-h" style="--d:${d}" data-h="${sec.id}">${box(hState(sec.id))}<span class="grow">${esc(sec.label)}</span><span class="faint xs">${under(sec.id).length}</span></div>`; last = last.slice(0, d); last[d] = sec.id; }
        });
        const s = gState(g), d = (g.path || []).length, kids = g.children.length > 1, ex = expanded.has(g.id) || (q && kids);
        return `${head}<div class="tr-g" style="--d:${d}">${kids ? `<button type="button" class="tr-x ${ex ? "open" : ""}" data-x="${g.id}" aria-label="Show nodes">${ic("right")}</button>` : `<span class="tr-x"></span>`}<label data-g="${g.id}">${box(s)}<span class="grow trunc">${esc(g.label)}</span>${g.badge ? `<span class="badge">${esc(g.badge)}</span>` : ""}<span class="faint xs">${g.count ?? g.children.length}</span></label></div>${kids && ex ? g.children.map((c) => `<label class="tr-l" style="--d:${d + 1}" data-l="${g.id}|${c.id}">${box(sel.groups.includes(g.id) || sel.leaves.some((l) => l.group === g.id && l.leaf === c.id) ? "on" : "off")}<span class="grow mono xs">${esc(c.label)}</span>${c.badge ? `<span class="badge xs">${esc(c.badge)}</span>` : ""}</label>`).join("") : ""}`;
      }).join("");
      p.querySelector(".tr-list").innerHTML = list || `<div class="empty sm">No match</div>`;
      p.querySelector("[data-n]").textContent = sel.groups.length + sel.leaves.length ? `${sel.groups.length + new Set(sel.leaves.map((l) => l.group)).size} selected` : "None selected = all";
    };
    trig.onclick = () => {
      const p = popover(trig, `<div class="pop-h"><label class="fsearch" style="flex:1;min-width:0">${ic("search")}<input placeholder="Search ${esc(label.toLowerCase())}s, nodes…" data-tq></label></div><div class="tr-list pop-b"></div><div class="pop-f"><span class="faint xs" data-n></span><span class="grow"></span><button type="button" class="linkbtn" data-all>Select all</button><button type="button" class="linkbtn" data-none>Clear</button></div>`, { width: 340, cls: "pop-tree" });
      trig.setAttribute("aria-expanded", "true");
      const q = () => p.querySelector("[data-tq]").value.toLowerCase();
      const changed = () => { render(p, q()); trig.innerHTML = `<span class="faint">${esc(label)}</span>${summary()}${ic("down", "faint")}`; onChange && onChange(sel); };
      p.addEventListener("click", (e) => {
        const x = e.target.closest("[data-x]"), h = e.target.closest("[data-h]"), g = e.target.closest("[data-g]"), l = e.target.closest("[data-l]");
        e.preventDefault();
        if (x) { expanded.has(x.dataset.x) ? expanded.delete(x.dataset.x) : expanded.add(x.dataset.x); render(p, q()); return; }
        if (h) { const on = hState(h.dataset.h) === "on"; under(h.dataset.h).forEach((gr) => { if ((gState(gr) === "on") === on) toggleG(gr); }); changed(); return; }
        if (g) { toggleG(groups.find((y) => y.id === g.dataset.g)); changed(); return; }
        if (l) { const [gi, li] = l.dataset.l.split("|"); toggleLeaf(groups.find((y) => y.id === gi), li); changed(); return; }
        if (e.target.closest("[data-all]")) { sel.groups = groups.map((y) => y.id); sel.leaves = []; changed(); return; }
        if (e.target.closest("[data-none]")) { sel.groups = []; sel.leaves = []; changed(); }
      });
      p.querySelector("[data-tq]").addEventListener("input", () => render(p, q()));
      render(p);
      if (!isPhone()) p.querySelector("[data-tq]").focus();
    };
    return sel;
  }

  /* ---------- Seq-style log events ---------- */
  const LV = { Verbose: ["VRB", "lv-vrb"], Debug: ["DBG", "lv-dbg"], Information: ["INF", "lv-inf"], Warning: ["WRN", "lv-wrn"], Error: ["ERR", "lv-err"], Fatal: ["FTL", "lv-ftl"] };
  const TPL = [
    ["Information", "HTTP {Method} {RequestPath} responded {StatusCode} in {Elapsed} ms", () => ({ Method: ["GET", "POST", "PUT"][rnd(3)], RequestPath: ["/api/cart", "/api/checkout", "/health", "/api/products/{id}"][rnd(4)], StatusCode: [200, 200, 201, 204][rnd(4)], Elapsed: (rnd(900) / 10).toFixed(1) })],
    ["Information", "Order {OrderId} placed by {CustomerId} for {Total}", () => ({ OrderId: "ord_" + (40000 + rnd(9999)), CustomerId: "cus_" + (1000 + rnd(900)), Total: (rnd(40000) / 100).toFixed(2) + " EUR" })],
    ["Debug", "Cache {Result} for key {CacheKey}", () => ({ Result: ["hit", "miss"][rnd(2)], CacheKey: "cart:" + rnd(9999) })],
    ["Warning", "Slow query took {Elapsed} ms: {Statement}", () => ({ Elapsed: 400 + rnd(900), Statement: "SELECT * FROM orders WHERE customer_id = $1" })],
    ["Warning", "Retrying {Operation} (attempt {Attempt} of {MaxAttempts})", () => ({ Operation: "PaymentCapture", Attempt: 1 + rnd(2), MaxAttempts: 3 })],
    ["Error", "Payment provider call failed with {StatusCode}", () => ({ StatusCode: [502, 503, 504][rnd(3)] }), "System.Net.Http.HttpRequestException: Response status code does not indicate success: 503 (Service Unavailable).\n   at Storefront.Payments.Client.CaptureAsync(String id) in /src/Payments/Client.cs:line 88\n   at Storefront.Checkout.Handler.Handle(Command cmd) in /src/Checkout/Handler.cs:line 41"],
    ["Verbose", "Heartbeat from {Node}", () => ({ Node: "lab-a" })],
    ["Information", "Sync batch {Batch} imported {Rows} rows in {Elapsed} ms", () => ({ Batch: rnd(999), Rows: rnd(5000), Elapsed: rnd(3000) })],
    ["Fatal", "Unhandled exception, process exiting", () => ({}), "System.InvalidOperationException: Port 443 is already in use.\n   at InvoiceApi.Program.Main(String[] args)"],
  ];
  let seed = 7;
  const rnd = (n) => { seed = (seed * 9301 + 49297) % 233280; return Math.floor((seed / 233280) * n); };
  function makeEvents(services, nodeName, n = 240) {
    const out = [];
    for (let i = 0; i < n; i++) {
      const s = services[rnd(services.length)];
      let t = TPL[rnd(TPL.length)];
      if (t[0] === "Fatal" && s.status !== "failed") t = TPL[0];
      const nid = s.nodes[rnd(s.nodes.length)];
      out.push({ ts: Date.now() - i * 41000 - rnd(30000), level: t[0], tpl: t[1], props: { ...t[2](), Service: s.name, Environment: window.UI.envOf(s.env).name }, exception: t[3], svc: s, node: nid, nodeName: nodeName(nid), container: s.kind === "container" || s.kind === "stack" ? `${s.name}.${1 + rnd(s.replicas[1] || 1)}` : null, source: s.kind === "winsvc" ? "eventlog" : s.kind === "daemon" ? "journal" : rnd(3) ? "ingest" : "container", trace: rnd(2) ? Math.random().toString(16).slice(2, 18) : null });
    }
    return out;
  }
  const renderMsg = (e) => esc(e.tpl).replace(/\{(\w+)\}/g, (_, k) => `<span class="prop" title="${k}">${esc(e.props[k] ?? "{" + k + "}")}</span>`);
  const plain = (e) => e.tpl.replace(/\{(\w+)\}/g, (_, k) => e.props[k] ?? "");

  /* logView(el, {services, fixed}) — fixed: service is preset (service page), hides the service tree. */
  function logView(el, { services, fixed, nodeName, groupsForTree }) {
    const all = makeEvents(services, nodeName);
    const st = { q: "", levels: new Set(), tree: null, source: new Set(), node: new Set(), live: true, limit: 60, open: new Set(), bucket: null };
    el.innerHTML = `<section class="card seq">
      <div class="seq-top">
        <label class="fsearch seq-q">${ic("search")}<input data-q placeholder='Text, or Property="value"   (Enter to run)' aria-label="Search events"><span class="kbd">↵</span></label>
        <div class="seq-ctl">${fixed ? "" : `<div data-tree class="treeslot"></div>`}
          <button type="button" class="fbtn" data-src>${ic("sliders")}<span>Source & node</span><b class="fcount" hidden></b></button>
          <div class="seg seq-range"><button type="button">15m</button><button type="button" class="on">1h</button><button type="button">24h</button><button type="button">7d</button></div>
          <button type="button" class="fbtn live on" data-live><span class="ldot"></span><span>Live</span></button>
        </div>
      </div>
      <div class="seq-lv" data-lv role="group" aria-label="Levels"></div>
      <div class="seq-hist" data-hist></div>
      <div class="tokens" data-tok hidden></div>
      <ul class="seq-list" data-list role="list"></ul>
      <div class="pager"><span class="muted sm" data-cnt></span><span class="grow"></span><button type="button" class="btn sm" data-more>Load older events</button></div>
    </section>`;
    const match = (e) => {
      if (st.levels.size && !st.levels.has(e.level)) return false;
      if (st.source.size && !st.source.has(e.source)) return false;
      if (st.node.size && !st.node.has(e.nodeName)) return false;
      if (st.tree && (st.tree.groups.length || st.tree.leaves.length) && !st.tree.groups.includes(e.svc.id) && !st.tree.leaves.some((l) => l.group === e.svc.id && l.leaf === e.node)) return false;
      if (st.bucket && (e.ts < st.bucket[0] || e.ts >= st.bucket[1])) return false;
      if (st.q) {
        const m = st.q.match(/^(\w+)\s*=\s*"?([^"]*)"?$/);
        if (m) return String(e.props[m[1]] ?? "").toLowerCase() === m[2].toLowerCase();
        return (plain(e) + " " + e.svc.name).toLowerCase().includes(st.q.toLowerCase());
      }
      return true;
    };
    const draw = () => {
      const base = all.filter((e) => { const keep = st.levels; st.levels = new Set(); const ok = match(e); st.levels = keep; return ok; });
      const rows = base.filter(match);
      el.querySelector("[data-lv]").innerHTML = `<span class="faint xs seq-lbl">Level</span><div class="lvseg">${Object.entries(LV).map(([l, [s, c]]) => `<button type="button" class="${st.levels.has(l) ? "on" : ""}" data-l="${l}"><span class="ldot ${c}"></span><span class="lname">${l}</span><span class="lshort">${s}</span><span class="c">${base.filter((e) => e.level === l).length}</span></button>`).join("")}</div>${st.levels.size ? `<button type="button" class="linkbtn" data-lclear>All levels</button>` : ""}`;

      // Stacked histogram by level; click a bar to zoom into that slice
      const N = 30, now = Date.now(), span = 3600000, bw = span / N;
      const buckets = Array.from({ length: N }, (_, i) => { const from = now - span + i * bw; const evs = base.filter((e) => e.ts >= from && e.ts < from + bw && (!st.levels.size || st.levels.has(e.level))); return { from, evs }; });
      const mx = Math.max(1, ...buckets.map((b) => b.evs.length));
      el.querySelector("[data-hist]").innerHTML = `<div class="hbars">${buckets.map((b, i) => `<button type="button" class="hb ${st.bucket && st.bucket[0] === b.from ? "on" : ""}" data-b="${i}" title="${b.evs.length} events · ${new Date(b.from).toLocaleTimeString()}">${["Fatal", "Error", "Warning", "Information", "Debug", "Verbose"].map((l) => { const n = b.evs.filter((e) => e.level === l).length; return n ? `<i class="${LV[l][1]}" style="height:${(n / mx) * 100}%"></i>` : ""; }).join("")}</button>`).join("")}</div><div class="row xs faint" style="justify-content:space-between"><span>1h ago</span>${st.bucket ? `<button type="button" class="linkbtn" data-bclear>Show whole range</button>` : "<span>click a bar to zoom</span>"}<span>now</span></div>`;
      el._buckets = buckets.map((b) => [b.from, b.from + bw]);

      const tok = [];
      st.source.forEach((v) => tok.push(`<span class="tok"><span class="faint">Source</span> ${v}<button type="button" data-us="${v}">${ic("x")}</button></span>`));
      st.node.forEach((v) => tok.push(`<span class="tok"><span class="faint">Node</span> @${v}<button type="button" data-un="${v}">${ic("x")}</button></span>`));
      const tk = el.querySelector("[data-tok]");
      tk.hidden = !tok.length;
      tk.innerHTML = tok.join("") + `<button type="button" class="linkbtn" data-sclear>Clear</button>`;
      const fc = el.querySelector("[data-src] .fcount");
      fc.hidden = !(st.source.size + st.node.size);
      fc.textContent = st.source.size + st.node.size;

      const shown = rows.slice(0, st.limit);
      let lastDay = "";
      el.querySelector("[data-list]").innerHTML = shown.length ? shown.map((e, i) => {
        const day = new Date(e.ts).toDateString();
        const sep = day !== lastDay ? `<li class="seq-day">${day === new Date().toDateString() ? "Today" : day}</li>` : "";
        lastDay = day;
        const [sh, c] = LV[e.level];
        const id = all.indexOf(e);
        const open = st.open.has(id);
        return `${sep}<li class="ev ${c} ${e.level === "Fatal" ? "fatal" : ""} ${i === 0 && st.live ? "fresh" : ""}"><button type="button" class="ev-row" data-ev="${id}" aria-expanded="${open}">${ic(open ? "down" : "right", "faint")}<time class="mono">${new Date(e.ts).toLocaleTimeString([], { hour12: false })}</time><span class="lchip ${c}">${sh}</span><span class="msg">${renderMsg(e)}</span><span class="origin">${fixed ? "" : `<span class="otag">${esc(e.svc.name)}</span>`}${e.container ? `<span class="mono">${esc(e.container)}</span>` : ""}<span class="mono">@${esc(e.nodeName)}</span>${e.exception ? `<span class="t-bad">exception</span>` : ""}<span class="src">${e.source}</span></span></button>${open ? detail(e) : ""}</li>`;
      }).join("") : `<li>${empty("search", "No events match", "Widen the time range or clear filters.")}</li>`;
      el.querySelector("[data-cnt]").innerHTML = `Showing <b>${shown.length}</b> of ${rows.length} events`;
      el.querySelector("[data-more]").hidden = shown.length >= rows.length;
    };
    const detail = (e) => `<div class="ev-d"><p>${esc(plain(e))}</p>${e.exception ? `<pre class="exc">${esc(e.exception)}</pre>` : ""}<div class="pgrid">
      ${[["Time", new Date(e.ts).toISOString()], ["Service", `<a href="service.html?id=${e.svc.id}#logs">${esc(e.svc.name)}</a>`], ["Environment", `<a href="environment.html?id=${e.svc.env}">${esc(e.props.Environment)}</a>`], ["Node", `<a href="node.html?id=${e.node}">${esc(e.nodeName)}</a>`], ["Source", e.source], ...(e.container ? [["Container", `<span class="mono">${e.container}</span>`]] : []), ["Trace", e.trace ? `<span class="mono">${e.trace}</span>` : "—"], ...Object.entries(e.props).filter(([k]) => !["Service", "Environment"].includes(k)).map(([k, v]) => [k, `<span class="mono">${esc(v)}</span> <button type="button" class="linkbtn xs" data-pf='${k}="${esc(v)}"'>= filter</button>`])].map(([k, v]) => `<div class="pk">${k}</div><div class="pv">${v}</div>`).join("")}
    </div></div>`;
    el.addEventListener("click", (ev) => {
      const t = ev.target;
      const l = t.closest("[data-l]"), r = t.closest("[data-ev]"), b = t.closest("[data-b]"), pf = t.closest("[data-pf]");
      if (pf) { st.q = pf.dataset.pf; el.querySelector("[data-q]").value = st.q; draw(); return; }
      if (l) { st.levels.has(l.dataset.l) ? st.levels.delete(l.dataset.l) : st.levels.add(l.dataset.l); draw(); return; }
      if (r) { const id = +r.dataset.ev; st.open.has(id) ? st.open.delete(id) : st.open.add(id); st.live = false; el.querySelector("[data-live]").classList.remove("on"); draw(); return; }
      if (b) { const k = el._buckets[+b.dataset.b]; st.bucket = st.bucket && st.bucket[0] === k[0] ? null : k; draw(); return; }
      if (t.closest("[data-bclear]")) { st.bucket = null; draw(); return; }
      if (t.closest("[data-lclear]")) { st.levels.clear(); draw(); return; }
      if (t.closest("[data-more]")) { st.limit += 60; draw(); return; }
      if (t.closest("[data-live]")) { st.live = !st.live; t.closest("[data-live]").classList.toggle("on", st.live); return; }
      if (t.closest("[data-us]")) { st.source.delete(t.closest("[data-us]").dataset.us); draw(); return; }
      if (t.closest("[data-un]")) { st.node.delete(t.closest("[data-un]").dataset.un); draw(); return; }
      if (t.closest("[data-sclear]")) { st.source.clear(); st.node.clear(); draw(); return; }
      const src = t.closest("[data-src]");
      if (src) {
        const facet = (title, key, vals) => `<div class="facet"><div class="facet-h">${title}</div>${vals.map(([v, lab]) => `<label class="cbx"><input type="checkbox" data-k="${key}" value="${v}" ${st[key].has(v) ? "checked" : ""}><span class="box">${ic("check")}</span><span class="grow">${lab}</span><span class="faint xs">${all.filter((e) => (key === "node" ? e.nodeName : e.source) === v).length}</span></label>`).join("")}</div>`;
        const nodes = [...new Set(all.map((e) => e.nodeName))].sort();
        const p = popover(src, `<div class="pop-h"><b>Source & node</b></div><div class="pop-b">${facet("Source", "source", [["ingest", "Sent by services (CLEF/Seq)"], ["container", "Container output"], ["journal", "Native service journal"], ["eventlog", "Windows event log"]])}${facet("Node", "node", nodes.map((n) => [n, "@" + n]))}</div>`, { width: 300 });
        p.addEventListener("change", (x) => { const s = st[x.target.dataset.k]; x.target.checked ? s.add(x.target.value) : s.delete(x.target.value); draw(); });
      }
    });
    el.querySelector("[data-q]").addEventListener("keydown", (e) => { if (e.key === "Enter") { st.q = e.target.value.trim(); draw(); } });
    el.querySelector("[data-q]").addEventListener("input", (e) => { if (!e.target.value) { st.q = ""; draw(); } });
    if (!fixed && groupsForTree) treeSelect(el.querySelector("[data-tree]"), { label: "Service", placeholder: "All services", groups: groupsForTree, onChange: (s) => { st.tree = s; draw(); } });

    // Live tail: new events arrive every few seconds while Live is on
    const iv = setInterval(() => {
      if (!document.body.contains(el)) return clearInterval(iv);
      if (!st.live) return;
      const e = makeEvents(services, nodeName, 1)[0];
      e.ts = Date.now();
      all.unshift(e);
      draw();
    }, 2500);
    draw();
  }

  /* ---------- Tabs (URL hash keeps the tab) ---------- */
  function tabs(el, list) {
    const root = typeof el === "string" ? document.querySelector(el) : el;
    root.innerHTML = `<div class="tabs" role="tablist">${list.map((t) => `<button type="button" role="tab" data-t="${t.id}">${t.icon ? ic(t.icon) : ""}<span>${t.label}</span>${t.count != null ? `<span class="tc">${t.count}</span>` : ""}</button>`).join("")}</div><div data-body></div>`;
    const show = (id) => {
      const t = list.find((x) => x.id === id) || list[0];
      root.querySelectorAll("[data-t]").forEach((b) => { b.classList.toggle("on", b.dataset.t === t.id); b.setAttribute("aria-selected", b.dataset.t === t.id); });
      const on = root.querySelector(`[data-t="${t.id}"]`);
      on.scrollIntoView({ block: "nearest", inline: "nearest" });
      // A fresh element per tab, so listeners bound by the previous tab's components go away with it
      const body = document.createElement("div");
      body.dataset.body = "";
      root.querySelector("[data-body]").replaceWith(body);
      t.render(body);
      history.replaceState(null, "", location.search + "#" + t.id);
    };
    root.querySelector(".tabs").addEventListener("click", (e) => { const b = e.target.closest("[data-t]"); if (b) show(b.dataset.t); });
    show(location.hash.slice(1));
    return { show };
  }

  /* ---------- Overlays ---------- */
  function overlay(html, cls) {
    const s = document.createElement("div");
    s.className = "scrim";
    s.innerHTML = `<div class="${cls}" role="dialog" aria-modal="true">${html}</div>`;
    s.addEventListener("click", (e) => { if (e.target === s || e.target.closest("[data-close]")) s.remove(); });
    document.body.appendChild(s);
    if (cls === "drawer") resizable(s.firstElementChild);
    return s;
  }
  /* Resizable drawer: drag the left edge (or use arrow keys on it). Width is remembered per browser;
     double-click the edge to reset. The body is a size container, so forms reflow to the width (see app.css). */
  const DRW_KEY = "forge-drawer-w", DRW_MIN = 380, DRW_DEF = 440, DRW_WIDE = 820;
  function resizable(dr) {
    const max = () => Math.max(DRW_MIN, innerWidth - 96);
    const tool = () => dr.querySelector("[data-drwide]");
    const setW = (w, save) => {
      w = Math.round(Math.min(max(), Math.max(DRW_MIN, w)));
      dr.style.width = w + "px";
      dr.dataset.size = w < 520 ? "s" : w < 760 ? "m" : "l";
      const b = tool();
      if (b) { const wide = w >= 700; b.innerHTML = ic(wide ? "narrow" : "widen"); b.title = wide ? "Narrow drawer" : "Widen drawer"; b.setAttribute("aria-label", b.title); }
      if (save) localStorage.setItem(DRW_KEY, w);
      return w;
    };
    const hd = dr.querySelector(".hd");
    hd?.querySelector("[data-close]")?.insertAdjacentHTML("beforebegin", `<button type="button" class="iconbtn drw-tool" data-drwide></button>`);
    dr.insertAdjacentHTML("afterbegin", `<div class="drw-grip" role="separator" aria-orientation="vertical" aria-label="Resize drawer" tabindex="0" title="Drag to resize · double-click to reset"><i></i></div>`);
    setW(+localStorage.getItem(DRW_KEY) || DRW_DEF);
    const grip = dr.firstElementChild;
    grip.addEventListener("pointerdown", (e) => {
      if (isPhone()) return;
      e.preventDefault();
      grip.setPointerCapture(e.pointerId);
      const x0 = e.clientX, w0 = dr.offsetWidth;
      dr.classList.add("resizing");
      const move = (ev) => setW(w0 + (x0 - ev.clientX));
      const up = () => { dr.classList.remove("resizing"); setW(dr.offsetWidth, true); grip.removeEventListener("pointermove", move); grip.removeEventListener("pointerup", up); grip.removeEventListener("pointercancel", up); };
      grip.addEventListener("pointermove", move);
      grip.addEventListener("pointerup", up);
      grip.addEventListener("pointercancel", up);
    });
    grip.addEventListener("dblclick", () => { localStorage.removeItem(DRW_KEY); setW(DRW_DEF); });
    grip.addEventListener("keydown", (e) => {
      const d = { ArrowLeft: 40, ArrowRight: -40 }[e.key];
      if (d) { e.preventDefault(); setW(dr.offsetWidth + d, true); }
      else if (e.key === "Home") { e.preventDefault(); setW(max(), true); }
      else if (e.key === "End") { e.preventDefault(); setW(DRW_MIN, true); }
    });
    dr.addEventListener("click", (e) => { if (e.target.closest("[data-drwide]")) setW(dr.offsetWidth >= 700 ? DRW_DEF : DRW_WIDE, true); });
  }
  /* Drawer: short forms and details. Long forms get their own page instead. */
  const drawer = (title, body, foot = `<button class="btn" data-close>Close</button>`, sub = "") => overlay(`<div class="hd"><div class="grow"><h2>${title}</h2>${sub ? `<div class="xs muted">${sub}</div>` : ""}</div><button class="iconbtn" data-close aria-label="Close">${ic("x")}</button></div><div class="bd">${body}</div><div class="ft">${foot}</div>`, "drawer");
  const modal = (title, body, foot) => overlay(`<div class="hd"><h2 class="grow">${title}</h2><button class="iconbtn" data-close aria-label="Close">${ic("x")}</button></div><div class="bd">${body}</div><div class="ft">${foot || `<button class="btn" data-close>Cancel</button><button class="btn pri" data-close data-toast="Saved">Save</button>`}</div>`, "modal");
  const confirmBox = (title, text, verb = "Confirm", danger) => modal(title, `<p style="margin:0">${text}</p>`, `<button class="btn" data-close>Cancel</button><button class="btn ${danger ? "danger solid" : "pri"}" data-close data-toast="${verb}: queued as a job">${verb}</button>`);

  function toast(msg, icon = "check") {
    let box = document.querySelector(".toasts");
    if (!box) { box = document.createElement("div"); box.className = "toasts"; document.body.appendChild(box); }
    const t = document.createElement("div");
    t.className = "toast";
    t.innerHTML = `<span class="t-ic">${ic(icon)}</span><span>${esc(msg)}</span>`;
    box.appendChild(t);
    setTimeout(() => t.remove(), 3200);
  }

  /* Global behaviours: data-toast, data-confirm, switches, segmented controls, pickers, info tips, / to search. */
  document.addEventListener("click", (e) => {
    const tip = e.target.closest("[data-tip]");
    if (tip) { const t = TIPS[+tip.dataset.tip]; popover(tip, `<div class="pop-h">${ic("book")}<b>${t.title}</b></div><div class="pop-b tip">${t.html}</div>`, { width: 340, cls: "pop-tip" }); return; }
    const c = e.target.closest("[data-confirm]");
    if (c) { const [t, x, v, d] = c.dataset.confirm.split("|"); confirmBox(t, x, v, d === "danger"); return; }
    const t = e.target.closest("[data-toast]");
    if (t) toast(t.dataset.toast);
    const sw = e.target.closest(".switch");
    if (sw) { sw.classList.toggle("on"); sw.setAttribute("aria-checked", sw.classList.contains("on")); }
    const seg = e.target.closest(".seg button");
    if (seg && !seg.closest(".lvseg")) { seg.parentElement.querySelectorAll("button").forEach((b) => b.classList.remove("on")); seg.classList.add("on"); }
    const pk = e.target.closest(".pick[data-group]");
    if (pk) { document.querySelectorAll(`.pick[data-group="${pk.dataset.group}"]`).forEach((p) => p.classList.remove("on")); pk.classList.add("on"); }
    const pm = e.target.closest(".pick[data-multi]");
    if (pm) pm.classList.toggle("on");
  });
  document.addEventListener("keydown", (e) => {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") { e.preventDefault(); palette(); }
    if (e.key === "Escape") { closePop(); document.querySelector(".scrim")?.remove(); document.body.classList.remove("nav-open"); }
    if (e.key === "/" && !e.target.closest("input,textarea,select")) { const s = document.querySelector("[data-q]"); if (s) { e.preventDefault(); s.focus(); } }
  });

  /* Command palette (Ctrl/Cmd+K) */
  function palette() {
    const D = window.DB;
    const items = [
      ...D.projects.map((p) => ({ icon: "folder", t: p.name, k: "Project", href: `project.html?id=${p.id}` })),
      ...D.envs.map((e) => ({ icon: "layers", t: `${D.projects.find((p) => p.id === e.project).name} / ${e.name}`, k: "Environment", href: `environment.html?id=${e.id}` })),
      ...D.services.map((s) => ({ icon: KIND[s.kind].icon, t: `${s.name} · ${envPath(s.env)}`, k: "Service", href: `service.html?id=${s.id}` })),
      ...D.nodes.map((n) => ({ icon: "server", t: n.name, k: "Node", href: `node.html?id=${n.id}` })),
      ...D.groups.map((g) => ({ icon: "tag", t: `${byId("clusters", g.cluster).name} / ${g.name}`, k: "Node group", href: `cluster.html?id=${g.cluster}#groups` })),
      ...D.clusters.map((c) => ({ icon: "cluster", t: c.name, k: "Cluster", href: `cluster.html?id=${c.id}` })),
      { icon: "plus", t: "New service", k: "Action", href: "new-service.html" },
      { icon: "plus", t: "New cluster", k: "Action", href: "new-cluster.html" },
      { icon: "plus", t: "New project", k: "Action", href: "projects.html#new" },
      { icon: "plus", t: "Add node", k: "Action", href: "nodes.html#add" },
      { icon: "logs", t: "Search logs", k: "Action", href: "logs.html" },
      { icon: "net", t: "Network map", k: "Action", href: "networks.html" },
    ];
    const s = overlay(`<label class="pal-in">${ic("search")}<input placeholder="Jump to a project, service, node, or action…"></label><div class="res"></div><div class="pal-f xs faint"><span><span class="kbd">↑↓</span> move</span><span><span class="kbd">↵</span> open</span><span><span class="kbd">esc</span> close</span></div>`, "palette");
    const inp = s.querySelector("input"), res = s.querySelector(".res");
    let sel = 0, cur = [];
    const draw = () => {
      const q = inp.value.toLowerCase();
      cur = items.filter((i) => (i.t + i.k).toLowerCase().includes(q)).slice(0, 12);
      res.innerHTML = cur.map((i, n) => `<a class="it ${n === sel ? "on" : ""}" href="${i.href}"><span class="it-ic">${ic(i.icon)}</span>${esc(i.t)}<span class="k">${i.k}</span></a>`).join("") || `<div class="empty">No match</div>`;
    };
    inp.addEventListener("input", () => { sel = 0; draw(); });
    inp.addEventListener("keydown", (e) => {
      if (e.key === "ArrowDown") { sel = Math.min(sel + 1, cur.length - 1); draw(); e.preventDefault(); }
      if (e.key === "ArrowUp") { sel = Math.max(sel - 1, 0); draw(); e.preventDefault(); }
      if (e.key === "Enter" && cur[sel]) location.href = cur[sel].href;
    });
    draw();
    inp.focus();
  }

  /* Lookups shared by pages */
  const D = () => window.DB;
  const byId = (list, id) => D()[list].find((x) => x.id === id);
  const envOf = (id) => byId("envs", id);
  const projOf = (id) => byId("projects", id);
  const envPath = (eid) => { const e = envOf(eid); return `${projOf(e.project).name} / ${e.name}`; };

  /* ---------- Shell: sidebar (off-canvas on phones), top bar, bottom nav ---------- */
  const NAV = [
    ["", [["index.html", "home", "Overview", "home"], ["apps.html", "grid", "Applications", "apps"]]],
    ["Workloads", [["projects.html", "folder", "Projects", "projects"], ["services.html", "box", "Services", "services"], ["templates.html", "grid", "Templates", "templates"]]],
    ["Infrastructure", [["clusters.html", "cluster", "Clusters", "clusters"], ["nodes.html", "server", "Nodes", "nodes"], ["networks.html", "net", "Networks", "networks"], ["docker.html", "whale", "Docker", "docker"]]],
    ["Traffic", [["ingress.html", "globe", "Ingress", "ingress"]]],
    ["Observe", [["logs.html", "logs", "Logs", "logs"], ["alerts.html", "bell", "Alerts", "alerts"], ["jobs.html", "activity", "Jobs", "jobs"], ["audit.html", "shield", "Audit log", "audit"]]],
    ["Admin", [["team.html", "users", "Team & access", "team"], ["access.html", "lock", "App access", "access"], ["secrets.html", "key", "Secrets & registries", "secrets"], ["settings.html", "cog", "Settings", "settings"]]],
  ];
  function shell({ nav, crumbs = [], body }) {
    const open = D().alerts.filter((a) => a.state === "open").length;
    const running = D().jobs.filter((j) => j.status === "running" || j.status === "queued").length;
    const counts = { alerts: [open, "bad"], jobs: [running, ""], services: [D().services.length, ""], nodes: [D().nodes.length, ""] };
    if (localStorage.getItem("forge-theme") === "dark") document.documentElement.dataset.theme = "dark";
    // Branding (Settings > Branding): name, tagline, logo and accent colours
    const B = JSON.parse(localStorage.getItem("forge-brand") || "null");
    if (B && B.color) { const r = document.documentElement.style; r.setProperty("--accent", B.color); r.setProperty("--accent-2", B.color2 || B.color); r.setProperty("--grad", `linear-gradient(135deg, ${B.color} 0%, ${B.color2 || B.color} 100%)`); }
    const bName = (B && B.name) || "Orbyn Forge", bSub = (B && B.sub) || "control plane", bLogo = B && B.logo ? `<img src="${B.logo}" alt="">` : ic("zap");
    const back = crumbs.length > 1 ? crumbs[crumbs.length - 2] : null;
    document.body.innerHTML = `<div class="app">
      <aside class="side" aria-label="Main">
        <div class="brand"><div class="logo">${bLogo}</div><div>${esc(bName)}<small>${esc(bSub)}</small></div><button class="iconbtn only-phone" data-navclose aria-label="Close menu">${ic("x")}</button></div>
        <nav class="nav">${NAV.map(([g, items]) => `${g ? `<div class="grp">${g}</div>` : ""}${items.map(([h, i, l, k]) => `<a href="${h}" class="${nav === k ? "on" : ""}">${ic(i)}<span>${l}</span>${counts[k] && counts[k][0] ? `<span class="n ${counts[k][1]}">${counts[k][0]}</span>` : ""}</a>`).join("")}`).join("")}</nav>
      </aside>
      <div class="navscrim" data-navclose></div>
      <main class="main">
        <header class="top">
          <button class="iconbtn only-phone" data-navopen aria-label="Open menu">${ic("menu")}</button>
          ${back ? `<a class="iconbtn only-phone" href="${back[1]}" aria-label="Back">${ic("left")}</a>` : ""}
          <nav class="crumbs" aria-label="Breadcrumb">${crumbs.map((c, i) => (i === crumbs.length - 1 ? `<b>${c[0]}</b>` : `<a href="${c[1]}">${c[0]}</a><span class="sep">/</span>`)).join("")}</nav>
          <button type="button" class="search" onclick="UI.palette()">${ic("search")}<span class="grow">Search or jump to…</span><span class="kbd">Ctrl K</span></button>
          <button type="button" class="iconbtn only-phone" onclick="UI.palette()" aria-label="Search">${ic("search")}</button>
          <a class="iconbtn hide-phone" href="new-service.html" title="New service">${ic("plus")}</a>
          <a class="iconbtn" href="alerts.html" title="Alerts">${ic("bell")}${open ? '<span class="pip"></span>' : ""}</a>
          <button type="button" class="acct" data-acct aria-haspopup="menu" aria-label="Account menu"><span class="avatar">AB</span><span class="acct-t"><b>Abdullah</b><small>Owner</small></span>${ic("down")}</button>
        </header>
        <div class="page" id="page">${body || ""}</div>
      </main>
      <nav class="bnav" aria-label="Quick">${[["index.html", "home", "Home", "home"], ["projects.html", "folder", "Projects", "projects"], ["new-service.html", "plus", "", "new"], ["nodes.html", "server", "Nodes", "nodes"], ["logs.html", "logs", "Logs", "logs"]].map(([h, i, l, k]) => `<a href="${h}" class="${nav === k ? "on" : ""} ${k === "new" ? "fab" : ""}">${ic(i)}${l ? `<span>${l}</span>` : ""}</a>`).join("")}</nav>
    </div>`;
    document.body.addEventListener("click", (e) => {
      if (e.target.closest("[data-navopen]")) document.body.classList.add("nav-open");
      if (e.target.closest("[data-navclose]")) document.body.classList.remove("nav-open");
      const ab = e.target.closest("[data-acct]");
      if (ab) {
        const dark = document.documentElement.dataset.theme === "dark";
        popover(ab, `<div class="acct-h"><span class="avatar" style="width:38px;height:38px">AB</span><div><b>Abdullah</b><div class="xs muted">abdullah@orbyntech.com</div><span class="badge b-acc xs">Owner · Acme Inc</span></div></div>
          <div class="pop-b menu">
            <a href="profile.html">${ic("users")}Profile</a>
            <a href="profile.html#security">${ic("shield")}Security & MFA</a>
            <a href="profile.html#tokens">${ic("key")}API tokens</a>
            <a href="profile.html#prefs">${ic("cog")}Preferences</a>
            <button type="button" onclick="UI.theme();UI.closePop()">${ic(dark ? "sparkles" : "moon")}${dark ? "Light" : "Dark"} theme<span class="kbd" style="margin-left:auto">T</span></button>
            <hr>
            <a href="team.html">${ic("users")}Team & access</a>
            <a href="docs/" onclick="event.preventDefault();UI.toast(\"Opens the documentation\")">${ic("book")}Documentation</a>
            <hr>
            <a href="login.html" class="danger">${ic("out")}Sign out</a>
          </div>`, { width: 250, cls: "pop-acct" });
      }
    });
    return document.getElementById("page");
  }
  const theme = () => {
    const d = document.documentElement.dataset.theme === "dark" ? "" : "dark";
    document.documentElement.dataset.theme = d;
    localStorage.setItem("forge-theme", d);
  };
  const phead = (title, sub, acts = "", tip) => `<div class="phead"><div class="ph-t"><h1>${title}${tip ? info(tip[0], tip[1]) : ""}</h1>${sub ? `<p>${sub}</p>` : ""}</div><div class="acts">${acts}</div></div>`;

  /* ---------- Bottom-docked console ----------
     Two session kinds share one dock: "term" (SSH / exec terminal on xterm.js) and "logs" (live log tail).
     open({ kind, title, targets:[{id,label}], prompt, banner }) adds a session; tabs, resize, min/max, close. */
  const XTERM = "https://cdn.jsdelivr.net/npm/@xterm/xterm@5.5.0";
  let xtermP = null;
  const loadXterm = () => xtermP || (xtermP = new Promise((res, rej) => {
    const css = document.createElement("link");
    css.rel = "stylesheet";
    css.href = `${XTERM}/css/xterm.css`;
    document.head.appendChild(css);
    const s = document.createElement("script");
    s.src = `${XTERM}/lib/xterm.js`;
    s.onload = () => (window.Terminal ? res(window.Terminal) : rej(new Error("no xterm")));
    s.onerror = rej;
    document.head.appendChild(s);
    setTimeout(() => rej(new Error("timeout")), 6000);
  }));
  const FAKE = { ls: "node_modules  package.json  server.js  dist", pwd: "/app", whoami: "app", hostname: "worker-1", "ps aux": "PID USER  CMD\r\n  1 app   node server.js\r\n 27 app   /bin/sh", env: "NODE_ENV=production\r\nPORT=8080\r\nDATABASE_URL=•••• (secret)", "df -h": "Filesystem  Size  Used Avail Use%\r\noverlay      58G   21G   37G  36%", uptime: " 14:02:11 up 20 days,  load average: 0.41, 0.38, 0.35" };
  const LOGL = [["INF", "lv-inf", "HTTP GET /api/tasks responded 200 in 12.4 ms"], ["INF", "lv-inf", "Job sync.batch processed 482 rows"], ["DBG", "lv-dbg", "Cache hit for key project:7"], ["WRN", "lv-wrn", "Slow query took 812 ms"], ["INF", "lv-inf", "HTTP POST /api/tasks responded 201 in 31.0 ms"], ["ERR", "lv-err", "Upstream rustfs:9000 timed out after 5000 ms"]];
  const dock = (() => {
    let el = null, sessions = [], cur = 0, h = Number(localStorage.getItem("forge-dock-h")) || 320, state = "open", tick = null, split = false, seq = 0, listOpen = localStorage.getItem("forge-dock-list") !== "0" && innerWidth > 760;
    let fs = Number(localStorage.getItem("forge-dock-fs")) || 12.5;
    const s0 = () => sessions[cur];
    const KINDS = { term: { icon: "terminal", label: "Terminal" }, ssh: { icon: "server", label: "SSH" }, logs: { icon: "logs", label: "Logs" } };
    const kindOf = (s) => (s.kind === "logs" ? "logs" : s.ssh ? "ssh" : "term");
    const tgt = (s) => s.targets.find((t) => t.id === s.target)?.label || s.base;
    const elapsed = (s) => { const t = Math.floor((Date.now() - s.started) / 1000); return `${String(Math.floor(t / 60)).padStart(2, "0")}:${String(t % 60).padStart(2, "0")}`; };
    const SHELLS = (s) => (s.prompt.startsWith("PS") ? ["pwsh", "powershell", "cmd"] : s.ssh ? ["bash", "zsh", "sh"] : ["/bin/sh", "/bin/bash", "/bin/ash"]);

    // Terminal sessions keep their own DOM node (xterm instance) across redraws
    const mountTerm = (s) => {
      if (s.node) return s.node;
      s.node = document.createElement("div");
      s.node.className = "xt-host";
      const fallback = () => {
        s.node.innerHTML = `<div class="dock-term" data-fterm style="font-size:${fs}px">${s.banner ? `<div class="o faint">${esc(s.banner)}</div>` : ""}<div class="dock-in"><span class="k">${esc(s.prompt)}</span><input data-dinput spellcheck="false" autocomplete="off" aria-label="Command"></div></div>`;
        s.node.addEventListener("keydown", (e) => {
          if (!e.target.matches("[data-dinput]") || e.key !== "Enter") return;
          const cmd = e.target.value, out = FAKE[cmd.trim()] ?? (cmd.trim() ? `sh: ${cmd.split(" ")[0]}: not found` : "");
          e.target.closest(".dock-in").insertAdjacentHTML("beforebegin", `<div><span class="k">${esc(s.prompt)}</span> ${esc(cmd)}</div><div class="o">${esc(out).replace(/\r\n/g, "\n")}</div>`);
          s.transcript.push(`${s.prompt} ${cmd}`, out);
          e.target.value = "";
        });
      };
      loadXterm().then((Terminal) => {
        const t = new Terminal({ fontFamily: "Cascadia Code, JetBrains Mono, Consolas, monospace", fontSize: fs, cursorBlink: true, scrollback: 5000, theme: { background: "#0a1626", foreground: "#d4e4f4", cursor: "#6fd3ef", selectionBackground: "#2b4a70", cyan: "#6fd3ef", green: "#6fdca6", red: "#ff8796", yellow: "#f2c063", brightBlack: "#5f7d9c" }, convertEol: true });
        t.open(s.node);
        const fit = () => { const cw = fs * 0.61, ch = fs * 1.48, r = s.node.getBoundingClientRect(); if (r.width && r.height) { t.resize(Math.max(20, Math.floor((r.width - 16) / cw)), Math.max(4, Math.floor((r.height - 8) / ch))); s.size = `${t.cols}×${t.rows}`; const z = el?.querySelector("[data-dsize]"); if (z && s === s0()) z.textContent = s.size; } };
        s.fit = fit;
        new ResizeObserver(fit).observe(s.node);
        t.writeln(`\x1b[90m${s.ssh ? "ssh" : "exec"} · connecting to ${tgt(s)}…\x1b[0m`);
        if (s.banner) t.writeln(`\x1b[90m${s.banner}\x1b[0m`);
        t.writeln(`\x1b[32m✔\x1b[0m \x1b[90mconnected · session recorded to the audit log\x1b[0m`);
        const prompt = () => t.write(`\x1b[36m${s.prompt}\x1b[0m `);
        prompt();
        let line = "";
        t.onData((d) => {
          if (d === "\r") { const out = FAKE[line.trim()] ?? (line.trim() ? `sh: ${line.split(" ")[0]}: not found` : ""); s.transcript.push(`${s.prompt} ${line}`, out); t.write("\r\n" + (out ? out + "\r\n" : "")); line = ""; prompt(); }
          else if (d === "\x7f") { if (line) { line = line.slice(0, -1); t.write("\b \b"); } }
          else if (d === "\x0c") { t.clear(); }
          else if (d >= " ") { line += d; t.write(d); }
        });
        s.term = t;
        fit();
        t.focus();
      }).catch(fallback);
      return s.node;
    };
    const logLine = (s) => { const [lv, c, m] = LOGL[Math.floor(Math.random() * LOGL.length)]; const src = s.target === "all" || !s.target ? s.targets[1 + Math.floor(Math.random() * Math.max(1, s.targets.length - 1))]?.label.split(" ")[0] || s.base : tgt(s).split(" ")[0]; return { lv, c, m, src, ts: new Date().toISOString().slice(11, 23) }; };
    const LV = ["All", "INF", "WRN", "ERR"];
    const visibleLines = (s) => s.lines.filter((l) => (s.lv === "All" || (s.lv === "INF" ? l.lv !== "DBG" : s.lv === "WRN" ? l.lv === "WRN" || l.lv === "ERR" : l.lv === s.lv)) && (!s.q || (l.m + l.src).toLowerCase().includes(s.q.toLowerCase())));
    const hl = (txt, q) => { const e = esc(txt); if (!q) return e; const i = txt.toLowerCase().indexOf(q.toLowerCase()); return i < 0 ? e : esc(txt.slice(0, i)) + `<mark>${esc(txt.slice(i, i + q.length))}</mark>` + esc(txt.slice(i + q.length)); };
    const renderLogs = (pane, s) => {
      const v = pane.querySelector("[data-dlogs]");
      if (!v) return;
      const rows = visibleLines(s);
      v.className = `dock-logs ${s.wrap ? "wrap" : ""} ${s.ts ? "" : "nots"}`;
      v.style.fontSize = fs - 0.5 + "px";
      v.innerHTML = rows.length ? rows.map((l) => `<div class="dl ${l.c}"><span class="ts">${l.ts}</span><span class="lchip ${l.c}">${l.lv}</span><span class="src">${esc(l.src)}</span><span class="msg">${hl(l.m, s.q)}</span></div>`).join("") : `<div class="dk-empty">${ic("filter")} No lines match${s.q ? ` “${esc(s.q)}”` : ""}.</div>`;
      if (s.follow) v.scrollTop = v.scrollHeight;
      const c = el?.querySelector(`[data-dcount="${pane.dataset.pane}"]`);
      if (c) c.textContent = `${rows.length} of ${s.lines.length} lines`;
    };
    const tb = (attr, icon, title, on) => `<button type="button" class="dk-ib ${on ? "on" : ""}" ${attr} title="${title}" aria-label="${title}">${ic(icon)}</button>`;
    const toolbar = (s, i) => {
      const tsel = s.targets.length > 1 ? `<select class="input fsel dk-sel" data-dtarget="${i}" aria-label="Target">${s.targets.map((t) => `<option ${t.id === s.target ? "selected" : ""} value="${t.id}">${esc(t.label)}</option>`).join("")}</select>` : `<span class="dk-chip">${ic(s.ssh ? "server" : "box")}${esc(tgt(s))}</span>`;
      if (s.kind === "logs")
        return `${tsel}<label class="dk-search">${ic("search")}<input data-dq="${i}" value="${esc(s.q)}" placeholder="Filter lines" spellcheck="false"></label><div class="seg dock-seg">${LV.map((l) => `<button type="button" class="${s.lv === l ? "on" : ""}" data-dlv="${i}|${l}">${l}</button>`).join("")}</div><span class="dk-sep"></span>${tb(`data-dfollow="${i}"`, "down", "Follow new lines", s.follow)}${tb(`data-dwrap="${i}"`, "menu", "Wrap long lines", s.wrap)}${tb(`data-dts="${i}"`, "clock", "Show timestamps", s.ts)}<span class="grow"></span><span class="dk-meta hide-phone" data-dcount="${i}"></span>${tb(`data-dpause="${i}"`, s.paused ? "play" : "pause", s.paused ? "Resume" : "Pause", s.paused)}${tb(`data-dclear="${i}"`, "trash", "Clear")}${tb(`data-ddl="${i}"`, "download", "Download .log")}`;
      return `${tsel}<select class="input fsel dk-sel" data-dshell="${i}" aria-label="Shell">${SHELLS(s).map((x) => `<option ${x === s.shell ? "selected" : ""}>${x}</option>`).join("")}</select><span class="dk-status ${s.status}"><i></i><span>${s.status === "connected" ? "Connected" : "Connecting…"}</span><span class="dk-meta" data-delapsed="${i}">${elapsed(s)}</span></span><span class="grow"></span><span class="dk-meta hide-phone">${s.ssh ? "SSH" : "exec"} · ${s.latency} ms</span>${tb(`data-dcopy="${i}"`, "copy", "Copy selection")}${tb(`data-dtclear="${i}"`, "trash", "Clear (Ctrl+L)")}${tb(`data-dreconn="${i}"`, "restart", "Reconnect")}${tb(`data-ddl="${i}"`, "download", "Download transcript")}`;
    };
    const pane = (s, i, multi) => `<div class="dk-pane ${i === cur ? "focus" : ""}" data-pane="${i}">${multi ? `<div class="dk-ph"><span class="dk-kic k-${kindOf(s)}">${ic(KINDS[kindOf(s)].icon)}</span><b>${esc(s.title)}</b><span class="faint">${esc(tgt(s))}</span><span class="dk-dot ${dotOf(s)}"></span></div>` : ""}<div class="dk-view" data-dview="${i}">${s.kind === "logs" ? `<div class="dock-logs" data-dlogs></div>` : ""}</div></div>`;
    const dotOf = (x) => (x.kind === "logs" ? (x.paused ? "paused" : "live") : x.status);
    const item = (x, i, shown) => `<div class="dk-item ${i === cur ? "on" : ""} ${shown.includes(i) && shown.length > 1 ? "shown" : ""}" data-dt="${i}" role="tab" aria-selected="${i === cur}" tabindex="0"><span class="dk-kic k-${kindOf(x)}">${ic(KINDS[kindOf(x)].icon)}</span><span class="dk-tt"><b>${esc(x.title)}</b><small>${esc(tgt(x))}</small></span><span class="dk-dot ${dotOf(x)}"></span><span class="dk-x" data-dclose="${i}" role="button" aria-label="Close ${esc(x.title)}">${ic("x")}</span></div>`;
    const draw = () => {
      const s = s0();
      const shown = split && sessions.length > 1 && state !== "min" ? [cur, (cur + 1) % sessions.length] : [cur];
      const groups = [["Terminals", sessions.map((x, i) => [x, i]).filter(([x]) => x.kind === "term")], ["Logs", sessions.map((x, i) => [x, i]).filter(([x]) => x.kind === "logs")]].filter(([, g]) => g.length);
      el.className = `dock ${state} ${shown.length > 1 ? "dsplit" : ""} ${listOpen ? "list" : ""}`;
      el.style.height = state === "open" ? h + "px" : "";
      el.innerHTML = `<div class="dock-grip" data-dgrip title="Drag to resize"></div>
        <header class="dk-head"><div class="dk-cur" data-dlist title="Sessions"><span class="dk-kic k-${kindOf(s)}">${ic(KINDS[kindOf(s)].icon)}</span><b>${esc(s.title)}</b><span class="dk-dot ${dotOf(s)}"></span>${sessions.length > 1 ? `<span class="dk-count">${sessions.length}</span>` : ""}</div>
          ${state === "min" ? `<span class="grow"></span>` : `<div class="dk-tools">${toolbar(s, cur)}</div>`}
          <div class="dk-win">${tb("data-dnew", "plus", "New session")}${sessions.length > 1 ? tb("data-dsplit", "columns", split ? "Single view" : "Split view", split) : ""}${tb("data-dlist", "menu", listOpen ? "Hide session list" : "Show session list", listOpen)}<span class="dk-sep"></span>${tb("data-dmin", state === "min" ? "down" : "minus", state === "min" ? "Restore" : "Minimise")}${tb("data-dmax", state === "max" ? "layers" : "stack", state === "max" ? "Restore size" : "Maximise")}${tb("data-dquit", "x", "Close all sessions")}</div></header>
        ${state === "min" ? "" : `<div class="dk-body" data-dbody><div class="dk-main">${shown.map((i) => pane(sessions[i], i, shown.length > 1)).join("")}</div>
          <aside class="dk-list" aria-label="Sessions" role="tablist">${groups.map(([g, xs]) => `<div class="dk-lh">${g}<span>${xs.length}</span></div>${xs.map(([x, i]) => item(x, i, shown)).join("")}`).join("")}
            <div class="dk-lnew"><button type="button" data-dkind="term">${ic("terminal")}Terminal</button><button type="button" data-dkind="logs">${ic("logs")}Log tail</button></div></aside></div>
        <footer class="dk-foot"><span class="dk-dot ${dotOf(s)}"></span><span>${s.kind === "logs" ? (s.paused ? "Paused" : "Streaming") : s.status === "connected" ? "Connected" : "Connecting"}</span><span class="faint">·</span><span class="ell">${esc(KINDS[kindOf(s)].label)} · ${esc(tgt(s))}</span><span class="grow"></span><span class="hide-phone faint">${s.kind === "logs" ? `${s.rate} lines/s` : `<span data-dsize>${s.size || "—"}</span> · ${esc(s.shell)} · UTF-8`}</span><span class="hide-phone dk-rec">${ic("shield")}${s.kind === "logs" ? "read access" : "recorded · audited"}</span><span class="hide-phone faint"><kbd>Ctrl</kbd>+<kbd>\`</kbd></span></footer>`}`;
      if (state !== "min")
        shown.forEach((i) => {
          const x = sessions[i], p = el.querySelector(`[data-pane="${i}"]`);
          if (x.kind === "term") { p.querySelector("[data-dview]").appendChild(mountTerm(x)); if (i === cur) x.term?.focus(); setTimeout(() => x.fit?.(), 0); }
          else renderLogs(p, x);
        });
      document.body.classList.toggle("has-dock", state !== "min");
    };
    const newMenu = (anchor) => {
      const s = s0();
      const items = [["term", "terminal", "Terminal", s.ssh ? "Another SSH shell on this node" : "docker exec into a replica"], ["logs", "logs", "Log tail", "Live output from the replicas"]];
      const p = popover(anchor, `<div class="menu dk-menu">${items.map(([k, i, t, d]) => `<button type="button" class="mi" data-dkind="${k}">${ic(i)}<span><b>${t}</b><small>${d}</small></span></button>`).join("")}<hr><div class="xs faint" style="padding:4px 10px">Target: ${esc(tgt(s))}</div></div>`, { width: 270 });
      p?.addEventListener("click", (e) => { const b = e.target.closest("[data-dkind]"); if (!b) return; closePop(); open({ kind: b.dataset.dkind, title: s.base, targets: s.targets, prompt: s.prompt, banner: s.banner, ssh: s.ssh }); });
    };
    const download = (s) => { const text = s.kind === "logs" ? s.lines.map((l) => `${l.ts} ${l.lv} ${l.src} ${l.m}`).join("\n") : s.transcript.join("\n"); const a = document.createElement("a"); a.href = URL.createObjectURL(new Blob([text], { type: "text/plain" })); a.download = `${s.base}-${s.kind === "logs" ? "logs" : "session"}.${s.kind === "logs" ? "log" : "txt"}`; a.click(); toast(`Downloaded ${a.download}`); };
    const ensure = () => {
      if (el) return;
      el = document.createElement("section");
      el.setAttribute("aria-label", "Console");
      document.body.appendChild(el);
      tick = setInterval(() => {
        if (!el) return;
        sessions.forEach((s, i) => {
          if (s.kind === "logs" && !s.paused) { const n = 1 + Math.floor(Math.random() * 2); for (let k = 0; k < n; k++) s.lines.push(logLine(s)); s.rate = (n / 1.2).toFixed(1); if (s.lines.length > 1000) s.lines.splice(0, s.lines.length - 1000); const p = el.querySelector(`[data-pane="${i}"]`); if (p) renderLogs(p, s); }
          const e = el.querySelector(`[data-delapsed="${i}"]`); if (e) e.textContent = elapsed(s);
        });
      }, 1200);
      el.addEventListener("click", (e) => {
        const t = e.target;
        const d = (k) => t.closest(`[data-${k}]`)?.dataset[k.replace(/-./g, (m) => m[1].toUpperCase())];
        const at = (k) => sessions[+d(k)];
        const cl = t.closest("[data-dclose]");
        if (cl) { e.stopPropagation(); const i = +cl.dataset.dclose; sessions[i].term?.dispose(); sessions.splice(i, 1); cur = Math.max(0, Math.min(cur, sessions.length - 1)); return sessions.length ? draw() : close(); }
        const pn = t.closest("[data-pane]"); if (pn && +pn.dataset.pane !== cur && !t.closest("button,select,input")) { cur = +pn.dataset.pane; return draw(); }
        const tab = t.closest("[data-dt]"); if (tab) { cur = +tab.dataset.dt; if (state === "min") state = "open"; if (innerWidth <= 760) listOpen = false; return draw(); }
        if (t.closest("[data-dnew]")) return newMenu(t.closest("[data-dnew]"));
        const nk = t.closest(".dk-lnew [data-dkind]"); if (nk) { const s = s0(); return open({ kind: nk.dataset.dkind, title: s.base, targets: s.targets, prompt: s.prompt, banner: s.banner, ssh: s.ssh }); }
        if (t.closest("[data-dlist]")) { if (state === "min") { state = "open"; return draw(); } listOpen = !listOpen; if (innerWidth > 760) localStorage.setItem("forge-dock-list", listOpen ? "1" : "0"); return draw(); }
        if (d("dlv")) { const [i, l] = d("dlv").split("|"); sessions[+i].lv = l; return renderLogs(el.querySelector(`[data-pane="${i}"]`), sessions[+i]), el.querySelectorAll(`[data-dlv^="${i}|"]`).forEach((b) => b.classList.toggle("on", b.dataset.dlv === `${i}|${l}`)); }
        for (const [k, f] of [["dfollow", "follow"], ["dwrap", "wrap"], ["dts", "ts"], ["dpause", "paused"]]) if (d(k) !== undefined) { const s = at(k); s[f] = !s[f]; return draw(); }
        if (d("dclear") !== undefined) { at("dclear").lines = []; return draw(); }
        if (d("dtclear") !== undefined) { const s = at("dtclear"); s.term ? s.term.clear() : s.node?.querySelectorAll(".dock-term > div:not(.dock-in)").forEach((x) => x.remove()); return; }
        if (d("dcopy") !== undefined) { const s = at("dcopy"); const sel = s.term?.getSelection?.() || ""; navigator.clipboard?.writeText(sel).catch(() => {}); return toast(sel ? "Copied selection" : "Select text in the terminal first"); }
        if (d("dreconn") !== undefined) { const s = at("dreconn"); s.status = "connecting"; draw(); s.term?.writeln(`\r\n\x1b[90m— reconnecting to ${tgt(s)} —\x1b[0m`); setTimeout(() => { s.status = "connected"; s.term?.writeln("\x1b[32m✔\x1b[0m \x1b[90mconnected\x1b[0m"); if (el) draw(); }, 900); return; }
        if (d("ddl") !== undefined) return download(at("ddl"));
        if (t.closest("[data-dsplit]")) { split = !split; return draw(); }
        if (t.closest("[data-dmin]")) { state = state === "min" ? "open" : "min"; return draw(); }
        if (t.closest("[data-dmax]")) { state = state === "max" ? "open" : "max"; return draw(); }
        if (t.closest("[data-dquit]")) return close();
      });
      el.addEventListener("dblclick", (e) => { if (e.target.closest(".dk-head") && !e.target.closest("button")) { state = state === "max" ? "open" : "max"; draw(); } });
      el.addEventListener("input", (e) => { const q = e.target.dataset.dq; if (q === undefined) return; sessions[+q].q = e.target.value; renderLogs(el.querySelector(`[data-pane="${q}"]`), sessions[+q]); });
      el.addEventListener("change", (e) => {
        const ti = e.target.dataset.dtarget, sh = e.target.dataset.dshell;
        if (ti !== undefined) { const s = sessions[+ti]; s.target = e.target.value; s.term?.writeln(`\r\n\x1b[90m— switched to ${tgt(s)} —\x1b[0m`); if (s.kind === "logs") s.lines.push({ lv: "INF", c: "lv-inf", m: `— now tailing ${tgt(s)} —`, src: "forge", ts: new Date().toISOString().slice(11, 23) }); draw(); }
        if (sh !== undefined) { const s = sessions[+sh]; s.shell = e.target.value; s.term?.writeln(`\r\n\x1b[90m— started ${s.shell} —\x1b[0m`); draw(); }
      });
      el.addEventListener("pointerdown", (e) => {
        if (!e.target.closest("[data-dgrip]") || state !== "open") return;
        const y0 = e.clientY, h0 = h;
        el.classList.add("resizing");
        const mv = (m) => { h = Math.max(160, Math.min(innerHeight - 120, h0 + (y0 - m.clientY))); el.style.height = h + "px"; };
        const up = () => { el?.classList.remove("resizing"); removeEventListener("pointermove", mv); removeEventListener("pointerup", up); localStorage.setItem("forge-dock-h", h); };
        addEventListener("pointermove", mv);
        addEventListener("pointerup", up);
      });
    };
    addEventListener("keydown", (e) => {
      if (!el) return;
      if (e.ctrlKey && e.key === "`") { e.preventDefault(); state = state === "min" ? "open" : "min"; draw(); }
      if (e.ctrlKey && (e.key === "=" || e.key === "-") && el.contains(document.activeElement)) { e.preventDefault(); fs = Math.max(10, Math.min(18, fs + (e.key === "=" ? 0.5 : -0.5))); localStorage.setItem("forge-dock-fs", fs); sessions.forEach((s) => { if (s.term) s.term.options.fontSize = fs; }); draw(); }
    });
    const close = () => { sessions.forEach((s) => s.term?.dispose()); clearInterval(tick); el?.remove(); el = null; sessions = []; cur = 0; state = "open"; split = false; document.body.classList.remove("has-dock"); };
    const open = ({ kind = "term", title, targets = [], prompt = "/app #", banner = "", ssh = false }) => {
      ensure();
      const n = sessions.filter((x) => x.base === title && x.kind === kind).length;
      if (kind === "term") targets = targets.filter((t) => t.id !== "all");
      const s = { id: ++seq, kind, base: title, title: `${title}${kind === "logs" ? " logs" : ""}${n ? ` (${n + 1})` : ""}`, targets, target: targets[0]?.id, prompt, banner, ssh, lines: [], lv: "All", q: "", follow: true, wrap: false, ts: true, paused: false, rate: "0.8", status: kind === "logs" ? "live" : "connecting", started: Date.now(), latency: 8 + Math.floor(Math.random() * 20), shell: prompt.startsWith("PS") ? "pwsh" : ssh ? "bash" : "/bin/sh", transcript: [] };
      if (kind === "logs") for (let i = 0; i < 24; i++) s.lines.push(logLine(s));
      else setTimeout(() => { s.status = "connected"; if (el && sessions.includes(s)) draw(); }, 700);
      sessions.push(s);
      cur = sessions.length - 1;
      if (state === "min") state = "open";
      draw();
    };
    return { open, close };
  })();

  /* ---------- Searchable dropdown: every <select class="input"> becomes a button + searchable listbox popover.
     The native select stays in the DOM (hidden) as the value holder, so change events still fire. */
  function enhanceSelects(scope = document) {
    scope.querySelectorAll("select.input:not([data-enh])").forEach((s) => {
      s.dataset.enh = "1";
      const b = document.createElement("button");
      b.type = "button";
      b.className = `dd ${s.classList.contains("fsel") ? "dd-sm" : ""}`;
      b.setAttribute("aria-haspopup", "listbox");
      if (s.getAttribute("aria-label")) b.setAttribute("aria-label", s.getAttribute("aria-label"));
      if (s.style.width) b.style.width = s.style.width;
      const label = () => {
        const sel = [...s.selectedOptions].map((o) => o.textContent);
        b.innerHTML = `<span class="trunc">${s.multiple ? (sel.length ? esc(sel.join(", ")) : '<span class="faint">Choose…</span>') : esc(sel[0] || "")}</span>${ic("down")}`;
      };
      label();
      s.after(b);
      s.addEventListener("change", label);

      // Searchable listbox: type to filter, arrows to move, Enter to pick, Esc to close
      const open = (seed = "") => {
        if (openPop && openPop.anchor === b) return closePop();
        const opts = [...s.options];
        const p = popover(b, `<div class="pop-h dd-h"><label class="fsearch dd-q">${ic("search")}<input data-ddq placeholder="Search ${opts.length} option${opts.length === 1 ? "" : "s"}…" aria-label="Search options" autocomplete="off" spellcheck="false"></label>${s.multiple ? `<button type="button" class="dd-act" data-ddall>All</button><button type="button" class="dd-act" data-ddnone>None</button>` : ""}</div><div class="pop-b dd-list" role="listbox"${s.multiple ? ' aria-multiselectable="true"' : ""}></div>`, { width: Math.max(b.offsetWidth, 240), cls: "dd-pop" });
        const list = p.querySelector(".dd-list");
        const q = p.querySelector("[data-ddq]");
        let act = 0;
        const items = () => [...list.querySelectorAll(".dd-opt:not(.dis)")];
        const mark = (txt, term) => {
          const k = term ? txt.toLowerCase().indexOf(term) : -1;
          return k < 0 ? esc(txt) : `${esc(txt.slice(0, k))}<mark>${esc(txt.slice(k, k + term.length))}</mark>${esc(txt.slice(k + term.length))}`;
        };
        const paint = (scroll = true) => {
          const it = items();
          it.forEach((x, k) => x.classList.toggle("act", k === act));
          if (scroll) it[act]?.scrollIntoView({ block: "nearest" });
        };
        const render = (keep) => {
          const term = q.value.trim().toLowerCase();
          const hits = opts.map((o, i) => [o, i]).filter(([o]) => !term || o.textContent.toLowerCase().includes(term));
          list.innerHTML = hits.length
            ? hits.map(([o, i]) => `<button type="button" class="dd-opt ${o.selected ? "on" : ""} ${o.disabled ? "dis" : ""}" data-oi="${i}" role="option" aria-selected="${o.selected}"${o.disabled ? " disabled" : ""}>${s.multiple ? `<span class="box ${o.selected ? "on" : ""}">${o.selected ? ic("check") : ""}</span>` : ""}<span class="grow trunc">${mark(o.textContent, term)}</span>${!s.multiple && o.selected ? ic("check") : ""}</button>`).join("")
            : `<div class="dd-empty">${ic("search")}No options match “${esc(q.value.trim())}”</div>`;
          act = keep ?? (term ? 0 : Math.max(0, items().findIndex((x) => x.classList.contains("on"))));
          paint();
        };
        const pick = (el) => {
          if (!el) return;
          const opt = s.options[+el.dataset.oi];
          if (s.multiple) { opt.selected = !opt.selected; render(act); }
          else { s.value = opt.value; closePop(); b.focus(); }
          s.dispatchEvent(new Event("change", { bubbles: true }));
        };
        p.addEventListener("click", (e) => {
          const o = e.target.closest("[data-oi]");
          if (o) return pick(o);
          const all = e.target.closest("[data-ddall]");
          if (all || e.target.closest("[data-ddnone]")) {
            items().forEach((x) => (s.options[+x.dataset.oi].selected = !!all));
            render(act);
            s.dispatchEvent(new Event("change", { bubbles: true }));
          }
        });
        list.addEventListener("mousemove", (e) => {
          const k = items().indexOf(e.target.closest(".dd-opt"));
          if (k >= 0 && k !== act) { act = k; paint(false); }
        });
        q.addEventListener("input", () => render());
        q.addEventListener("keydown", (e) => {
          const n = items().length;
          if (e.key === "ArrowDown") { e.preventDefault(); act = Math.min(n - 1, act + 1); paint(); }
          else if (e.key === "ArrowUp") { e.preventDefault(); act = Math.max(0, act - 1); paint(); }
          else if (e.key === "Home" && !q.value) { e.preventDefault(); act = 0; paint(); }
          else if (e.key === "End" && !q.value) { e.preventDefault(); act = n - 1; paint(); }
          else if (e.key === "Enter") { e.preventDefault(); pick(items()[act]); }
          else if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); closePop(); b.focus(); }
          else if (e.key === "Tab") closePop();
        });
        q.value = seed;
        render();
        if (!isPhone() || seed) q.focus();
      };
      b.addEventListener("click", () => open());
      b.addEventListener("keydown", (e) => {
        if (e.key === "ArrowDown") { e.preventDefault(); if (!(openPop && openPop.anchor === b)) open(); }
        else if (e.key.length === 1 && e.key !== " " && !e.ctrlKey && !e.metaKey && !e.altKey) { e.preventDefault(); if (openPop && openPop.anchor === b) closePop(); open(e.key); }
      });
    });
  }
  let enhQueued = false;
  new MutationObserver(() => { if (!enhQueued) { enhQueued = true; setTimeout(() => { enhQueued = false; enhanceSelects(); }, 0); } }).observe(document.documentElement, { childList: true, subtree: true });

  /* ---------- Monaco editor (VS Code engine) for YAML, JSON and files. Falls back to a plain editor offline. ---------- */
  const MONACO = "https://cdn.jsdelivr.net/npm/monaco-editor@0.52.0/min";
  let monacoP = null;
  const loadMonaco = () => monacoP || (monacoP = new Promise((res, rej) => {
    window.MonacoEnvironment = { getWorkerUrl: () => `data:text/javascript;charset=utf-8,${encodeURIComponent(`self.MonacoEnvironment={baseUrl:'${MONACO}/'};importScripts('${MONACO}/vs/base/worker/workerMain.js');`)}` };
    const s = document.createElement("script");
    s.src = `${MONACO}/vs/loader.js`;
    s.onload = () => { window.require.config({ paths: { vs: `${MONACO}/vs` } }); window.require(["vs/editor/editor.main"], () => res(window.monaco), rej); };
    s.onerror = rej;
    document.head.appendChild(s);
    setTimeout(() => rej(new Error("timeout")), 8000);
  }));
  function editor(el, { value = "", language = "yaml", file = "forge.yml", height = 380, readOnly = false, onChange } = {}) {
    const root = typeof el === "string" ? document.querySelector(el) : el;
    root.innerHTML = `<div class="ed"><div class="ed-bar"><span class="ed-tab">${ic("file")}${esc(file)}</span><span class="grow"></span><span class="badge b-line">${language.toUpperCase()}</span><span class="ed-st xs faint">loading editor…</span><button type="button" class="btn sm ghost" data-edfmt title="Format">${ic("sparkles")}</button><button type="button" class="btn sm ghost" data-edcopy title="Copy">${ic("copy")}</button></div><div class="ed-host" style="height:${height}px"></div></div>`;
    const host = root.querySelector(".ed-host"), stEl = root.querySelector(".ed-st");
    let api = { getValue: () => value, setValue: (v) => { value = v; } };
    const fallback = () => {
      host.innerHTML = `<div class="ed-fb"><pre class="ed-ln"></pre><textarea spellcheck="false">${esc(value)}</textarea></div>`;
      const ta = host.querySelector("textarea"), ln = host.querySelector(".ed-ln");
      const nums = () => { ln.textContent = ta.value.split("\n").map((_, i) => i + 1).join("\n"); };
      ta.addEventListener("input", () => { nums(); onChange && onChange(ta.value); });
      ta.addEventListener("scroll", () => (ln.scrollTop = ta.scrollTop));
      nums();
      stEl.textContent = "offline editor";
      api = { getValue: () => ta.value, setValue: (v) => { ta.value = v; nums(); } };
    };
    loadMonaco().then((monaco) => {
      if (!document.body.contains(host)) return;
      const dark = document.documentElement.dataset.theme === "dark";
      monaco.editor.defineTheme("forge", { base: "vs", inherit: true, rules: [{ token: "type", foreground: "1f6fc4" }, { token: "string", foreground: "0f8a8a" }, { token: "number", foreground: "c05a14" }, { token: "keyword", foreground: "7048c8" }], colors: { "editor.background": "#fbfdff", "editorLineNumber.foreground": "#a6b6c9", "editor.lineHighlightBackground": "#eef5fa", "editorGutter.background": "#f3f8fc" } });
      const ed = monaco.editor.create(host, { value, language, theme: dark ? "vs-dark" : "forge", readOnly, minimap: { enabled: !isPhone() }, fontSize: 12.5, fontFamily: "Cascadia Code, JetBrains Mono, Consolas, monospace", automaticLayout: true, scrollBeyondLastLine: false, padding: { top: 10 }, renderLineHighlight: "all", smoothScrolling: true, tabSize: 2 });
      ed.onDidChangeModelContent(() => onChange && onChange(ed.getValue()));
      stEl.textContent = "Monaco";
      api = { getValue: () => ed.getValue(), setValue: (v) => ed.setValue(v) };
    }).catch(fallback);
    root.addEventListener("click", (e) => {
      if (e.target.closest("[data-edcopy]")) { navigator.clipboard?.writeText(api.getValue()); toast("Copied"); }
      if (e.target.closest("[data-edfmt]")) toast("Formatted");
    });
    return { get value() { return api.getValue(); }, set value(v) { api.setValue(v); } };
  }

  /* ---------- Self-test (?selftest=1): click through tabs, filters, pager, popovers; report errors ---------- */
  const errors = [];
  addEventListener("error", (e) => errors.push(e.message + (e.error && e.error.stack ? " @ " + e.error.stack.split("\n").slice(1, 3).join(" | ") : "")));
  async function selftest() {
    const wait = (ms) => new Promise((r) => setTimeout(r, ms));
    const log = [];
    const clickAll = async (sel, max = 30) => { const els = [...document.querySelectorAll(sel)].slice(0, max); for (const el of els) { if (document.body.contains(el)) { el.click(); await wait(10); } } return els.length; };
    const exercise = async () => {
      log.push("filters:" + (await clickAll("[data-filters]", 2)));
      document.querySelectorAll(".pop input[type=checkbox]").forEach((c, i) => { if (i < 2) { c.click(); } });
      closePop();
      log.push("view:" + (await clickAll("[data-view]", 1)));
      // Flat layout, then move the first column down with Alt+ArrowDown; the header order must change
      await clickAll('.pop [data-grp="0"]', 1);
      const firstRow = document.querySelector(".pop .colrow[draggable]");
      if (firstRow) {
        const th0 = document.querySelector(".dt th")?.textContent;
        firstRow.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", altKey: true, bubbles: true }));
        await wait(10);
        const th1 = document.querySelector(".dt th")?.textContent;
        if (th0 === th1) errors.push("column reorder did not change the header");
        log.push("reorder");
      }
      closePop();
      log.push("quick:" + (await clickAll("[data-qv]", 6)));
      await clickAll('[data-qv="all"]', 3);
      log.push("pager:" + (await clickAll("[data-pg]:not([disabled])", 3)));
      log.push("sort:" + (await clickAll("th.sortable", 4)));
      log.push("tree:" + (await clickAll(".tsel", 1)));
      await clickAll(".pop [data-h]", 2);
      await clickAll(".pop [data-x]", 2);
      await clickAll(".pop [data-l]", 2);
      closePop();
      log.push("lv:" + (await clickAll("[data-l]", 3)));
      log.push("ev:" + (await clickAll("[data-ev]", 2)));
      log.push("hb:" + (await clickAll("[data-b]", 1)));
      log.push("tips:" + (await clickAll("[data-tip]", 3)));
      closePop();
      log.push("groups:" + (await clickAll("[data-gk]", 2)));
      log.push("dd:" + (await clickAll(".dd", 2)));
      await clickAll(".pop .dd-opt", 1);
      closePop();
    };
    await wait(50);
    await exercise();
    const tabIds = [...document.querySelectorAll(".tabs [data-t]")].map((b) => b.dataset.t);
    for (const id of tabIds) {
      const b = document.querySelector(`.tabs [data-t="${id}"]`);
      if (b) { b.click(); await wait(30); await exercise(); }
    }
    // Inner tab sets (e.g. Docker inside a node) and drawers
    const opened = [];
    for (const b of [...document.querySelectorAll("[data-drawer-test]")].slice(0, 4)) { b.click(); await wait(20); opened.push(!!document.querySelector(".drawer,.modal")); document.querySelectorAll(".scrim").forEach((s) => s.remove()); }
    const overflow = document.documentElement.scrollWidth > innerWidth + 1;
    document.body.dataset.selftest = JSON.stringify({ errors, tabs: tabIds.length, drawers: opened.length, overflowX: overflow, steps: log.length });
  }
  addEventListener("load", () => { if (qs("selftest")) setTimeout(selftest, 100); });

  window.UI = { ic, esc, qs, ago, mb, badge, kind, KIND, TONE, modeBadge, tile, bar, spark, series, chart, card, kpi, viz, empty, hint, info, popover, closePop, table, treeSelect, logView, editor, dock, enhanceSelects, tabs, drawer, modal, confirmBox, toast, palette, shell, phead, theme, byId, envOf, projOf, envPath, isPhone };
})();
