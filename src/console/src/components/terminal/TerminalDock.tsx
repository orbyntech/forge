import { Link } from "@tanstack/react-router";
import {
  ArrowDown,
  ArrowUp,
  ChevronDown,
  ChevronUp,
  ClipboardPaste,
  Container,
  Copy,
  Download,
  Eraser,
  ExternalLink,
  Maximize2,
  Minimize2,
  PanelBottomClose,
  Plus,
  RotateCw,
  ScrollText,
  Search,
  Settings2,
  SquareTerminal,
  Undo2,
  X,
} from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";

import { sessionLabel, useTerminals, type TermSession } from "../../app/terminals";
import { useToast } from "../../app/toast";
import LogPane from "../LogPane";
import { Badge, Button, IconButton } from "../ui";
import { NewSession } from "./NewSession";
import { type PaneStatus, type TerminalHandle, relayName } from "./paneTypes";
import { RecordedDot, RecordedMark } from "./RecordedMark";
import { TerminalPane } from "./TerminalPane";
import { TerminalSettings } from "./TerminalSettings";

export const stateDot: Record<string, string> = {
  connecting: "bg-warn animate-pulse",
  held: "bg-warn",
  waiting: "bg-warn",
  ready: "bg-ok",
  closed: "bg-faint",
  error: "bg-bad",
};

const STATE_WORD: Record<string, string> = { held: "needs an answer", waiting: "waiting for an approval" };
/** A session's state for the status line. */
export const stateWord = (state: string | undefined): string => STATE_WORD[state ?? ""] ?? state ?? "connecting";

const MIN_H = 160;

/**
 * Bottom-docked, resizable terminal workspace. Mounted once in the shell, so
 * sessions survive navigation; collapsing only hides the panes.
 */
export default function TerminalDock({ onHide }: { onHide(): void }) {
  const t = useTerminals();
  const toast = useToast();
  const [status, setStatus] = useState<Record<string, PaneStatus>>({});
  const [findOpen, setFindOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [newOpen, setNewOpen] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const handles = useRef<Record<string, TerminalHandle | null>>({});
  const drag = useRef<{ y: number; h: number } | null>(null);

  const cur = t.sessions.find((s) => s.key === t.active);
  const isLog = cur?.kind === "logs";
  const current = cur && !cur.detached ? handles.current[cur.key] : null;
  const st = cur ? status[cur.key] : undefined;
  const expanded = t.dock.open;
  const height = t.dock.maximized ? "calc(100vh - 7rem)" : `${t.dock.height}px`;

  const onStatus = useCallback((key: string, s: PaneStatus) => setStatus((m) => ({ ...m, [key]: { ...s } })), []);

  // Drag the top edge to resize.
  useEffect(() => {
    const move = (e: PointerEvent) => {
      if (!drag.current) return;
      const max = window.innerHeight * 0.85;
      t.setDock({ height: Math.round(Math.min(max, Math.max(MIN_H, drag.current.h + drag.current.y - e.clientY))), maximized: false });
    };
    const up = () => {
      drag.current = null;
      document.body.style.userSelect = "";
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    return () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
    };
  }, [t]);

  // Ctrl+` toggles the panel; Ctrl+Shift+T opens a session.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.ctrlKey && !e.shiftKey && e.code === "Backquote") {
        e.preventDefault();
        t.setDock({ open: !t.dock.open });
      } else if (e.ctrlKey && e.shiftKey && e.code === "KeyT") {
        e.preventDefault();
        setNewOpen(true);
      } else if (e.ctrlKey && e.shiftKey && e.code === "KeyF" && current) {
        e.preventDefault();
        setFindOpen(true);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [t, current]);

  const saveTranscript = () => {
    if (!current || !cur) return;
    const blob = new Blob([current.transcript()], { type: "text/plain" });
    const a = document.createElement("a");
    a.href = URL.createObjectURL(blob);
    a.download = `${cur.kind === "container" ? cur.containerName || "container" : cur.hostname}-${new Date().toISOString().replace(/[:.]/g, "-")}.log`;
    a.click();
    URL.revokeObjectURL(a.href);
  };

  const popOut = (s: TermSession) => {
    if (!t.detach(s.key)) toast("The browser blocked the pop-up window. Allow pop-ups for Forge and try again.", "error");
  };

  return (
    <section
      aria-label="Terminal sessions"
      className="relative flex shrink-0 flex-col border-t border-line bg-panel shadow-[0_-4px_16px_rgba(0,0,0,0.12)]"
      style={expanded ? { height } : undefined}
    >
      {expanded && (
        <div
          role="separator"
          aria-orientation="horizontal"
          aria-label="Resize terminal panel"
          className="absolute -top-1 right-0 left-0 z-10 h-2 cursor-row-resize hover:bg-accent/30"
          onPointerDown={(e) => {
            drag.current = { y: e.clientY, h: (e.currentTarget.parentElement?.offsetHeight ?? t.dock.height) };
            document.body.style.userSelect = "none";
          }}
          onDoubleClick={() => t.setDock({ maximized: !t.dock.maximized })}
        />
      )}

      {/* Tab strip */}
      <div className="flex h-9 shrink-0 items-center gap-1 border-b border-line bg-panel-2/60 px-2">
        <button className="flex items-center gap-1.5 px-1 text-xs font-semibold tracking-wide text-muted uppercase hover:text-fg" onClick={() => t.setDock({ open: !expanded })}>
          <SquareTerminal className="size-4 text-accent" /> Terminal
        </button>
        {/* On a phone the tabs have no room and the menu at the bottom covers the status line. */}
        <span className="inline-flex shrink-0 md:hidden">
          <RecordedDot status={st} />
        </span>
        <div className="flex min-w-0 flex-1 items-center gap-1 overflow-x-auto">
          {t.sessions.map((s) => (
            <div
              key={s.key}
              className={`group flex h-7 shrink-0 items-center gap-1.5 rounded-md border px-2 text-[12px] ${
                s.key === t.active && expanded ? "border-line bg-panel text-fg shadow-sm" : "border-transparent text-muted hover:bg-panel"
              }`}
            >
              <button
                className="flex items-center gap-1.5"
                title={`${sessionLabel(s)} — ${stateWord(status[s.key]?.state)}`}
                onClick={() => {
                  t.activate(s.key);
                  t.setDock({ open: true });
                }}
                onAuxClick={(e) => e.button === 1 && t.close(s.key)}
              >
                <span className={`size-2 rounded-full ${stateDot[status[s.key]?.state ?? "connecting"]}`} />
                {s.kind === "logs" && <ScrollText className="size-3 shrink-0 text-accent" aria-label="logs" />}
                {s.kind === "container" && <Container className="size-3 shrink-0 text-accent" aria-label="container shell" />}
                <span className="max-w-[220px] truncate font-mono">{sessionLabel(s)}</span>
                {s.role === "control" && !s.kind && <Badge tone="accent">control</Badge>}
                <RecordedDot status={status[s.key]} />
                {s.detached && <ExternalLink className="size-3 text-accent" aria-label="in a separate window" />}
              </button>
              <button aria-label={`Close ${sessionLabel(s)}`} className="rounded text-faint opacity-60 hover:text-fg group-hover:opacity-100" onClick={() => t.close(s.key)}>
                <X className="size-3.5" />
              </button>
            </div>
          ))}
          <IconButton label="New session (Ctrl+Shift+T)" onClick={() => setNewOpen(true)}>
            <Plus className="size-4" />
          </IconButton>
        </div>
        <div className="flex items-center gap-0.5">
          {expanded && (
            <>
              {!isLog && (
                <>
              <IconButton label="Find (Ctrl+Shift+F)" disabled={!current} onClick={() => setFindOpen((o) => !o)}>
                <Search className="size-4" />
              </IconButton>
              <IconButton label="Copy selection" disabled={!current} onClick={() => void current?.copySelection()}>
                <Copy className="size-4" />
              </IconButton>
              <IconButton label="Paste" disabled={!current} onClick={() => void current?.paste()}>
                <ClipboardPaste className="size-4" />
              </IconButton>
              <IconButton label="Clear scrollback" disabled={!current} onClick={() => current?.clear()}>
                <Eraser className="size-4" />
              </IconButton>
              <IconButton label="Save transcript" disabled={!current} onClick={saveTranscript}>
                <Download className="size-4" />
              </IconButton>
              <IconButton label="Reconnect" disabled={!current} onClick={() => current?.reconnect()}>
                <RotateCw className="size-4" />
              </IconButton>
              <IconButton label="Open in a separate window" disabled={!cur || cur.detached} onClick={() => cur && popOut(cur)}>
                <ExternalLink className="size-4" />
              </IconButton>
              <IconButton label="Terminal settings" onClick={() => setSettingsOpen(true)}>
                <Settings2 className="size-4" />
              </IconButton>
                </>
              )}
              <IconButton label={t.dock.maximized ? "Restore panel size" : "Maximize panel"} onClick={() => t.setDock({ maximized: !t.dock.maximized })}>
                {t.dock.maximized ? <Minimize2 className="size-4" /> : <Maximize2 className="size-4" />}
              </IconButton>
            </>
          )}
          <IconButton label={expanded ? "Collapse (Ctrl+`)" : "Expand (Ctrl+`)"} onClick={() => t.setDock({ open: !expanded })}>
            {expanded ? <ChevronDown className="size-4" /> : <ChevronUp className="size-4" />}
          </IconButton>
          <IconButton
            label="Close all sessions and hide"
            onClick={() => {
              t.closeAll();
              onHide();
            }}
          >
            <PanelBottomClose className="size-4" />
          </IconButton>
        </div>
      </div>

      {expanded && findOpen && current && !isLog && (
        <form
          className="flex items-center gap-2 border-b border-line px-3 py-1"
          onSubmit={(e) => {
            e.preventDefault();
            current.findNext(query);
          }}
        >
          <Search className="size-4 text-faint" />
          <input
            autoFocus
            data-bare className="min-w-0 flex-1 bg-transparent text-sm-dense outline-none"
            placeholder="Find in scrollback…"
            value={query}
            onChange={(e) => {
              setQuery(e.target.value);
              current.findNext(e.target.value);
            }}
            onKeyDown={(e) => {
              if (e.key === "Escape") {
                current.clearSearch();
                setFindOpen(false);
                current.focus();
              }
            }}
          />
          <IconButton label="Previous match" type="button" onClick={() => current.findPrevious(query)}>
            <ArrowUp className="size-4" />
          </IconButton>
          <IconButton label="Next match" type="submit">
            <ArrowDown className="size-4" />
          </IconButton>
          <IconButton
            label="Close find"
            type="button"
            onClick={() => {
              current.clearSearch();
              setFindOpen(false);
            }}
          >
            <X className="size-4" />
          </IconButton>
        </form>
      )}

      {/* Panes stay mounted while collapsed or detached so sessions keep running. */}
      <div className={`relative min-h-0 flex-1 ${expanded ? "flex" : "hidden"}`}>
        {t.sessions.map((s) => {
          const shown = expanded && s.key === t.active && !s.detached;
          return (
            <div key={s.key} className={`min-w-0 flex-1 ${shown ? "flex" : "hidden"}`}>
              {s.kind === "logs" && s.logs ? (
                <LogPane spec={s.logs} visible={shown} onStatus={(x) => onStatus(s.key, x)} />
              ) : (
              <TerminalPane
                ref={(h) => {
                  handles.current[s.key] = h;
                }}
                serverId={s.serverId}
                nodeName={s.hostname}
                login={s.login}
                container={s.kind === "container" ? s.containerId : undefined}
                themeId={t.prefs.themeId}
                fontSize={t.prefs.fontSize}
                copyOnSelect={t.prefs.copyOnSelect}
                visible={shown}
                relay={s.detached ? relayName(s.key) : undefined}
                onRelayRequest={(kind) => (kind === "attach" ? t.attach(s.key) : t.close(s.key))}
                onStatus={(x) => onStatus(s.key, x)}
              />
              )}
            </div>
          );
        })}
        {t.sessions.length === 0 && (
          <div className="grid flex-1 place-items-center p-6 text-center text-sm-dense text-muted">
            <div className="space-y-3">
              <p>No open sessions. Sessions stay connected while you move around the console.</p>
              <Button variant="primary" onClick={() => setNewOpen(true)}>
                <Plus className="size-4" /> New session
              </Button>
            </div>
          </div>
        )}
        {cur?.detached && (
          <div className="grid flex-1 place-items-center p-6 text-center text-sm-dense text-muted">
            <div className="space-y-3">
              <p>
                <span className="font-mono text-fg">{sessionLabel(cur)}</span> is open in a separate window. The session runs through this window — keep it open.
              </p>
              <div className="flex justify-center gap-2">
                <Button onClick={() => window.open("", `forge-term-${cur.key}`)?.focus()}>
                  <ExternalLink className="size-4" /> Show window
                </Button>
                <Button variant="primary" onClick={() => t.attach(cur.key)}>
                  <Undo2 className="size-4" /> Bring back to the panel
                </Button>
              </div>
            </div>
          </div>
        )}
      </div>

      {expanded && (
        <div className="flex h-6 shrink-0 items-center gap-4 border-t border-line bg-panel-2/60 px-3 font-mono text-2xs text-faint">
          {cur ? (
            <>
              <span className="flex items-center gap-1.5">
                <span className={`size-2 rounded-full ${stateDot[st?.state ?? "connecting"]}`} />
                {stateWord(st?.state)}
                {st?.state === "error" && st.message && <span className="truncate text-bad" title={st.message}>— {st.message}</span>}
              </span>
              {cur.kind === "logs" && cur.logs ? (
                <span className="flex min-w-0 items-center gap-1 truncate">
                  <Link to="/services/$serviceId" params={{ serviceId: cur.logs.appId }} className="hover:text-accent">
                    {cur.logs.name}
                  </Link>
                  <span>→</span>
                  <Link to="/nodes/$nodeId" params={{ nodeId: cur.logs.serverId }} className="hover:text-accent">
                    {cur.logs.node}
                  </Link>
                </span>
              ) : cur.kind === "container" && cur.containerId ? (
                <Link to="/nodes/$nodeId/containers/$containerId" params={{ nodeId: cur.serverId, containerId: cur.containerId }} className="hover:text-accent">
                  {sessionLabel(cur)}
                </Link>
              ) : (
                <Link to="/nodes/$nodeId" params={{ nodeId: cur.serverId }} className="hover:text-accent">
                  {sessionLabel(cur)}
                </Link>
              )}
              {!isLog && st?.cols && (
                <span>
                  {st.cols}×{st.rows}
                </span>
              )}
              {st?.latencyMs !== undefined && <span className={st.latencyMs > 250 ? "text-warn" : ""}>{st.latencyMs} ms</span>}
              {!isLog && <RecordedMark status={st} />}
              <span className="ml-auto hidden sm:inline">{isLog ? "service logs via the node's agent · Ctrl+` toggle" : cur.kind === "container" ? "exec via the node's agent · audited · Ctrl+` toggle" : "SSH certificate (5 min) · audited · Ctrl+` toggle"}</span>
            </>
          ) : (
            <span>Ctrl+Shift+T new session · Ctrl+` toggle panel</span>
          )}
        </div>
      )}

      <NewSession open={newOpen} onOpenChange={setNewOpen} />
      <TerminalSettings open={settingsOpen} onOpenChange={setSettingsOpen} />
    </section>
  );
}
