import "@xterm/xterm/css/xterm.css";
import { COPY_BLOCKED, copyText } from "../../lib/clipboard";

import { ClipboardAddon } from "@xterm/addon-clipboard";
import { FitAddon } from "@xterm/addon-fit";
import { SearchAddon } from "@xterm/addon-search";
import { SerializeAddon } from "@xterm/addon-serialize";
import { Unicode11Addon } from "@xterm/addon-unicode11";
import { WebLinksAddon } from "@xterm/addon-web-links";
import { WebglAddon } from "@xterm/addon-webgl";
import { Terminal } from "@xterm/xterm";
import { forwardRef, useCallback, useEffect, useImperativeHandle, useRef, useState } from "react";
import { PointerMenu, type PointerMenuState } from "../ui";

import { ApiError, csrfToken, get } from "../../api/client";
import { usePrefs } from "../../app/prefs";
import { AskMoreTime } from "../approvals/AskMoreTime";
import { HeldPane } from "./HeldPane";
import { type Hold, type HoldAnswer, closedLine, endsWithApproval, toHold } from "./hold";
import { PaneNotice } from "./PaneNotice";
import { flash, paneActions } from "./paneMenu";
import type { Notice, PaneStatus, RelayMsg, TerminalHandle } from "./paneTypes";
import { SEARCH_DECORATIONS, termColors } from "./themes";
import { shortId } from "../../lib/shortId";

interface Props {
  serverId: string;
  /** The node's name, for what is said about it. */
  nodeName: string;
  login: string;
  /**
   * When set, the pane opens a shell inside this Docker container (id or name)
   * on the node (`/servers/{id}/containers/{container}/shell`) instead of SSH.
   */
  container?: string;
  themeId: string;
  fontSize: number;
  copyOnSelect: boolean;
  /** Whether this pane is visible; hidden panes skip fitting. */
  visible: boolean;
  onStatus(s: PaneStatus): void;
  /**
   * Owner mode: when set, this pane also serves a pop-out window on the named
   * BroadcastChannel (output is mirrored, input and resizes are accepted).
   */
  relay?: string;
  /** Mirror mode: no WebSocket; the session is owned by another window. */
  mirrorOf?: string;
  /** Owner mode: the pop-out asked to come back / to end the session. */
  onRelayRequest?(kind: "attach" | "terminate"): void;
}

const encoder = new TextEncoder();

/**
 * One SSH session in an xterm.js terminal over the Forge WebSocket.
 * Keystrokes go out as binary frames; output arrives as binary frames; JSON
 * text frames carry control messages (auth, resize, ping and status).
 */
export const TerminalPane = forwardRef<TerminalHandle, Props>(function TerminalPane(
  { serverId, nodeName, login, container, themeId, fontSize, copyOnSelect, visible, onStatus, relay, mirrorOf, onRelayRequest },
  ref,
) {
  const colors = termColors(themeId, usePrefs().theme);
  // Same handshake and frames for both; only the endpoint differs.
  const endpoint = container ? `/api/v1/servers/${serverId}/containers/${encodeURIComponent(container)}/shell` : `/api/v1/servers/${serverId}/terminal`;
  const host = useRef<HTMLDivElement>(null);
  const term = useRef<Terminal | null>(null);
  const [menu, setMenu] = useState<PointerMenuState | null>(null);
  const openMenu = useRef<((x: number, y: number) => void) | null>(null);
  openMenu.current = (x, y) => {
    const t = term.current;
    if (!t) return;
    setMenu({ x, y, label: "Terminal", actions: paneActions(t) });
  };
  const fit = useRef<FitAddon | null>(null);
  const search = useRef<SearchAddon | null>(null);
  const serializer = useRef<SerializeAddon | null>(null);
  const socket = useRef<WebSocket | null>(null);
  const relayChan = useRef<BroadcastChannel | null>(null);
  const mirrorChan = useRef<BroadcastChannel | null>(null);
  const statusRef = useRef(onStatus);
  statusRef.current = onStatus;
  const requestRef = useRef(onRelayRequest);
  requestRef.current = onRelayRequest;
  const status = useRef<PaneStatus>({ state: "connecting" });
  const [notice, setNotice] = useState<Notice | undefined>();
  // The notice that was shown last. A pop-out gets it again with every status, also after it was hidden.
  const told = useRef("");
  const [hold, setHold] = useState<Hold | undefined>();
  const [asking, setAsking] = useState(false);
  // What the person may do and did about a held shell on this connection.
  const mayGlass = useRef(false);
  const glassNext = useRef(false);
  const minutes = useRef<number | null>(null);
  const approvedUntil = useRef<number | null>(null);
  const report = useCallback((s: Partial<PaneStatus>) => {
    status.current = { ...status.current, ...s };
    if ("notice" in s) {
      const key = s.notice ? `${s.notice.endsAt ?? ""} ${s.notice.message}` : "";
      if (key !== told.current) setNotice(s.notice);
      told.current = key;
    }
    if ("hold" in s) setHold(s.hold);
    statusRef.current(status.current);
    relayChan.current?.postMessage({ type: "status", status: status.current } satisfies RelayMsg);
  }, []);

  const sendControl = (msg: object) => {
    const ws = socket.current;
    if (ws?.readyState === WebSocket.OPEN) ws.send(JSON.stringify(msg));
  };
  // Before `ready` only pings and the answer to `held` may go out: the server
  // takes any other frame for that answer.
  const sendInput = (d: Uint8Array<ArrayBuffer>) => {
    const ws = socket.current;
    if (ws?.readyState === WebSocket.OPEN && status.current.state === "ready") ws.send(d);
  };
  const sendSize = (cols: number, rows: number) => {
    if (status.current.state === "ready") sendControl({ type: "resize", cols, rows });
  };

  const open = useCallback((qs: URLSearchParams) => {
    const t = term.current;
    if (!t) return;
    const proto = location.protocol === "https:" ? "wss" : "ws";
    const ws = new WebSocket(`${proto}://${location.host}${endpoint}?${qs}`);
    ws.binaryType = "arraybuffer";
    socket.current = ws;
    let failure: string | undefined;
    ws.onopen = () => ws.send(JSON.stringify({ type: "auth", csrf: csrfToken() ?? "" }));
    ws.onmessage = (m) => {
      if (m.data instanceof ArrayBuffer) {
        const bytes = new Uint8Array(m.data);
        t.write(bytes);
        relayChan.current?.postMessage({ type: "out", data: bytes } satisfies RelayMsg);
        return;
      }
      const msg = JSON.parse(m.data as string) as { type: string; message?: string; code?: string; reason?: string; t?: number; recorded?: boolean; recording?: boolean; ends_at?: number };
      const note = (line: string) => {
        t.writeln(line);
        relayChan.current?.postMessage({ type: "out", data: encoder.encode(`${line}\r\n`) } satisfies RelayMsg);
      };
      const held = toHold(msg);
      if (held) {
        if (held.phase === "held") {
          mayGlass.current = held.breakGlass;
          held.glass = glassNext.current;
          glassNext.current = false;
        } else held.breakGlass = mayGlass.current;
        report({ state: held.phase, hold: held });
      } else if (msg.type === "ready") {
        approvedUntil.current = minutes.current === null ? null : Date.now() + minutes.current * 60_000;
        report({ state: "ready", hold: undefined, message: undefined, cols: t.cols, rows: t.rows, recorded: msg.recorded === true, recording: msg.recording === true });
        // The size may have changed since the address was made.
        if (qs.get("cols") !== String(t.cols) || qs.get("rows") !== String(t.rows)) ws.send(JSON.stringify({ type: "resize", cols: t.cols, rows: t.rows }));
        if (!relayChan.current) t.focus();
      } else if (msg.type === "pong" && msg.t) {
        report({ latencyMs: Math.round(performance.now() - msg.t) });
      } else if (msg.type === "notice") {
        // The session goes on.
        const endsAt = msg.ends_at || undefined;
        report({ notice: { message: msg.message || "Your access to this node ends soon.", endsAt, extend: !endsWithApproval(endsAt, approvedUntil.current) } });
      } else if (msg.type === "error") {
        failure = msg.code;
        note(`\r\n\x1b[31m✖ ${msg.message ?? "connection failed"}\x1b[0m`);
        report({ state: "error", message: msg.message, hold: undefined });
      } else if (msg.type === "closed") {
        const line = closedLine(msg.reason);
        const ended = msg.reason === "window_closed" || msg.reason === "approval_ended";
        const failed = status.current.state === "error";
        // The error said it already.
        if (!failure || failure !== msg.reason) note(`\r\n\x1b[2m— ${line}\x1b[0m`);
        report({ state: failed ? "error" : "closed", message: failed ? status.current.message : msg.reason, hold: undefined, notice: ended ? { message: line, extend: msg.reason === "window_closed" } : undefined });
      }
    };
    ws.onclose = (e) => {
      if (socket.current !== ws) return;
      if (status.current.state === "connecting") {
        const why = e.code === 1006 ? "refused by the server (is this console's address in Settings > Server > Allowed hosts?)" : `closed (${e.code})`;
        t.writeln(`\r\n\x1b[31m✖ connection ${why}\x1b[0m`);
        report({ state: "error", message: why });
      } else if (status.current.state === "held" || status.current.state === "waiting") {
        const why = `the connection was lost${status.current.state === "waiting" ? "; the request stays open" : ""}`;
        t.writeln(`\r\n\x1b[31m✖ ${why}\x1b[0m`);
        report({ state: "error", message: why, hold: undefined });
      } else if (status.current.state === "ready") {
        report({ state: "closed", notice: undefined });
      }
    };
  }, [endpoint, report]);

  const connect = useCallback(() => {
    const t = term.current;
    if (!t) return;
    if (mirrorOf) {
      mirrorChan.current?.postMessage({ type: "reconnect" } satisfies RelayMsg);
      return;
    }
    socket.current?.close();
    report({ state: "connecting", message: undefined, latencyMs: undefined, recorded: undefined, recording: undefined, notice: undefined, hold: undefined });
    mayGlass.current = false;
    minutes.current = null;
    approvedUntil.current = null;
    const target = container ? `container ${container.slice(0, 24)} on ${shortId(serverId)}` : `${login}@${shortId(serverId)}`;
    t.writeln(`\x1b[2m— connecting to ${target} …\x1b[0m`);
    const qs = new URLSearchParams({ ...(container ? {} : { login }), cols: String(t.cols), rows: String(t.rows) });
    // Browsers hide why an upgrade was refused; ask first so the real reason
    // (MFA, permission, missing SSH endpoint…) shows, and step-up can prompt.
    // A server without a check route for the container shell answers 404/405:
    // then the upgrade is tried directly.
    // The check starts nothing, so it holds nothing: only the socket can ask.
    const ask = new URLSearchParams([...qs, ["ask", "true"]]);
    get(`${endpoint}/check?${qs}`).then(
      () => open(ask),
      (e: unknown) => {
        if (container && e instanceof ApiError && (e.status === 404 || e.status === 405)) {
          open(ask);
          return;
        }
        const why = e instanceof ApiError ? e.message : String(e);
        t.writeln(`\r\n\x1b[31m✖ ${why}\x1b[0m`);
        report({ state: "error", message: why });
      },
    );
  }, [login, serverId, container, endpoint, report, mirrorOf, open]);

  const answer = useCallback(
    (a: HoldAnswer) => {
      if (mirrorOf) {
        mirrorChan.current?.postMessage({ type: "answer", answer: a } satisfies RelayMsg);
        return;
      }
      minutes.current = a.minutes ?? null;
      sendControl(a);
    },
    [mirrorOf],
  );

  // Waiting takes no other answer, so break-glass starts over; the request stays open.
  const startGlass = useCallback(() => {
    if (mirrorOf) {
      mirrorChan.current?.postMessage({ type: "glass" } satisfies RelayMsg);
      return;
    }
    glassNext.current = true;
    connect();
  }, [mirrorOf, connect]);

  // Create the terminal once.
  useEffect(() => {
    const el = host.current;
    if (!el) return;
    const t = new Terminal({
      allowProposedApi: true,
      cursorBlink: true,
      cursorStyle: "bar",
      fontFamily: '"JetBrains Mono", "Cascadia Code", Menlo, Consolas, monospace',
      fontSize,
      lineHeight: 1.15,
      scrollback: 10_000,
      macOptionIsMeta: true,
      rightClickSelectsWord: false,
      theme: colors,
    });
    const f = new FitAddon();
    const s = new SearchAddon();
    const ser = new SerializeAddon();
    t.loadAddon(f);
    t.loadAddon(s);
    t.loadAddon(ser);
    t.loadAddon(new WebLinksAddon());
    t.loadAddon(new ClipboardAddon());
    const u = new Unicode11Addon();
    t.loadAddon(u);
    t.unicode.activeVersion = "11";
    t.open(el);
    try {
      const gl = new WebglAddon();
      gl.onContextLoss(() => gl.dispose()); // falls back to the DOM renderer
      t.loadAddon(gl);
    } catch {
      /* WebGL unavailable: DOM renderer */
    }
    // Clipboard like Windows Terminal: Ctrl+C copies when text is selected
    // (otherwise it is SIGINT), Ctrl+Shift+C always copies. Ctrl+V and
    // Ctrl+Shift+V (and Shift+Insert) use the browser's own paste event, which
    // xterm handles; that also works on plain-HTTP consoles where the
    // Clipboard API is unavailable. Ctrl+A selects all only with Shift
    // (plain Ctrl+A is the shell's start-of-line).
    t.attachCustomKeyEventHandler((e) => {
      if (e.type !== "keydown") return true;
      if (e.shiftKey && e.code === "Insert") return false;
      if (!e.ctrlKey && !e.metaKey) return true;
      if (e.code === "KeyC" && (e.shiftKey || t.hasSelection())) {
        if (t.hasSelection()) {
          void copyText(t.getSelection()).then((ok) => flash(ok ? "Copied" : COPY_BLOCKED));
          t.clearSelection();
        }
        return false;
      }
      if (e.code === "KeyV") return false;
      if (e.shiftKey && e.code === "KeyA") {
        t.selectAll();
        return false;
      }
      return true;
    });
    // Right-click: a menu with copy, paste, select all and clear.
    const onContext = (ev: MouseEvent) => {
      ev.preventDefault();
      openMenu.current?.(ev.clientX, ev.clientY);
    };
    el.addEventListener("contextmenu", onContext);
    t.onData((d) => {
      if (mirrorOf) mirrorChan.current?.postMessage({ type: "in", data: d } satisfies RelayMsg);
      else sendInput(encoder.encode(d));
    });
    t.onBinary((d) => {
      if (mirrorOf) {
        mirrorChan.current?.postMessage({ type: "in", data: d } satisfies RelayMsg);
        return;
      }
      sendInput(Uint8Array.from(d, (c) => c.charCodeAt(0)));
    });
    t.onResize(({ cols, rows }) => {
      if (mirrorOf) mirrorChan.current?.postMessage({ type: "resize", cols, rows } satisfies RelayMsg);
      else sendSize(cols, rows);
      report({ cols, rows });
    });
    term.current = t;
    fit.current = f;
    search.current = s;
    serializer.current = ser;
    f.fit();

    let ping: ReturnType<typeof setInterval> | undefined;
    if (mirrorOf) {
      // Mirror: the owner window holds the SSH session.
      const bc = new BroadcastChannel(mirrorOf);
      mirrorChan.current = bc;
      bc.onmessage = (ev: MessageEvent<RelayMsg>) => {
        const m = ev.data;
        if (m.type === "snapshot") {
          t.reset();
          t.write(m.data);
          report(m.status);
          // Take over the size of this window.
          bc.postMessage({ type: "resize", cols: t.cols, rows: t.rows } satisfies RelayMsg);
          t.focus();
        } else if (m.type === "out") {
          t.write(m.data);
        } else if (m.type === "status") {
          report({ ...m.status, cols: t.cols, rows: t.rows });
        } else if (m.type === "gone") {
          t.writeln(`\r\n\x1b[33m— ${m.reason}\x1b[0m`);
          report({ state: "closed", message: m.reason });
        }
      };
      bc.postMessage({ type: "hello" } satisfies RelayMsg);
    } else {
      connect();
      ping = setInterval(() => sendControl({ type: "ping", t: performance.now() }), 5000);
    }

    const ro = new ResizeObserver(() => {
      if (el.offsetParent !== null) f.fit();
    });
    ro.observe(el);
    return () => {
      if (ping) clearInterval(ping);
      el.removeEventListener("contextmenu", onContext);
      ro.disconnect();
      mirrorChan.current?.close();
      mirrorChan.current = null;
      const ws = socket.current;
      socket.current = null;
      ws?.close();
      t.dispose();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps -- settings apply below without recreating the session
  }, [serverId, login, container, mirrorOf]);

  // Owner side of a pop-out.
  useEffect(() => {
    if (!relay || mirrorOf) return;
    const bc = new BroadcastChannel(relay);
    relayChan.current = bc;
    bc.onmessage = (ev: MessageEvent<RelayMsg>) => {
      const m = ev.data;
      const t = term.current;
      if (!t) return;
      if (m.type === "hello") {
        bc.postMessage({ type: "snapshot", data: serializer.current?.serialize() ?? "", status: status.current } satisfies RelayMsg);
      } else if (m.type === "in") {
        sendInput(encoder.encode(m.data));
      } else if (m.type === "resize") {
        if (m.cols > 1 && m.rows > 1) t.resize(m.cols, m.rows);
      } else if (m.type === "reconnect") {
        t.reset();
        connect();
      } else if (m.type === "answer") {
        answer(m.answer);
      } else if (m.type === "glass") {
        startGlass();
      } else if (m.type === "attach" || m.type === "terminate") {
        requestRef.current?.(m.type);
      }
    };
    const bye = () => bc.postMessage({ type: "gone", reason: "the main Forge window was closed; session ended" } satisfies RelayMsg);
    window.addEventListener("beforeunload", bye);
    return () => {
      window.removeEventListener("beforeunload", bye);
      relayChan.current = null;
      bc.close();
    };
  }, [relay, mirrorOf, connect, answer, startGlass]);

  useEffect(() => {
    const t = term.current;
    if (!t) return;
    t.options.theme = colors;
    t.options.fontSize = fontSize;
    if (host.current?.offsetParent !== null) fit.current?.fit();
  }, [colors, fontSize]);

  useEffect(() => {
    const t = term.current;
    if (!t || !copyOnSelect) return;
    const d = t.onSelectionChange(() => {
      const sel = t.getSelection();
      if (sel) void copyText(sel);
    });
    return () => d.dispose();
  }, [copyOnSelect]);

  useEffect(() => {
    if (visible) {
      requestAnimationFrame(() => {
        fit.current?.fit();
        // The form of a held shell keeps the focus.
        if (!status.current.hold) term.current?.focus();
      });
    }
  }, [visible]);

  useImperativeHandle(
    ref,
    () => ({
      focus: () => term.current?.focus(),
      reconnect: () => {
        term.current?.reset();
        connect();
      },
      findNext: (q) => search.current?.findNext(q, { decorations: SEARCH_DECORATIONS }) ?? false,
      findPrevious: (q) => search.current?.findPrevious(q) ?? false,
      clearSearch: () => search.current?.clearDecorations(),
      clear: () => term.current?.clear(),
      copySelection: async () => {
        const sel = term.current?.getSelection();
        if (sel) flash((await copyText(sel)) ? "Copied" : COPY_BLOCKED);
      },
      paste: async () => {
        const txt = await navigator.clipboard?.readText();
        if (txt) term.current?.paste(txt);
      },
      transcript: () => {
        const t = term.current;
        if (!t) return "";
        const buf = t.buffer.active;
        const lines: string[] = [];
        for (let i = 0; i < buf.length; i++) lines.push(buf.getLine(i)?.translateToString(true) ?? "");
        return lines.join("\n").replace(/\n+$/, "\n");
      },
    }),
    [connect],
  );

  return (
    <div className="flex h-full w-full min-w-0 flex-col">
      {notice && <PaneNotice notice={notice} onAsk={() => setAsking(true)} onHide={() => setNotice(undefined)} />}
      {/* The fit addon counts its parent's padding as room for text, so the
          padding sits one element further out: otherwise the last row is cut. */}
      <div className="relative min-h-0 w-full flex-1 overflow-hidden px-2 py-1.5" style={{ background: colors.background }}>
        <div ref={host} className="h-full w-full overflow-hidden" />
        {hold && <HeldPane key={hold.phase} hold={hold} place={{ server: serverId, login, container }} onAnswer={answer} onBreakGlass={hold.phase === "waiting" && hold.breakGlass ? startGlass : undefined} />}
      </div>
      {asking && <AskMoreTime node={{ id: serverId, name: nodeName }} onClose={() => setAsking(false)} />}
      <PointerMenu menu={menu} onClose={() => setMenu(null)} />
    </div>
  );
});
