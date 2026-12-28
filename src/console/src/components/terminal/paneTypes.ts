// What a terminal pane says about its session, and the messages between the
// window that owns a session and a pop-out that mirrors it.
import type { Hold, HoldAnswer } from "./hold";

/** `held`: a command rule asks something first. `waiting`: for somebody's approval. */
type ConnState = "connecting" | "held" | "waiting" | "ready" | "closed" | "error";

export interface PaneStatus {
  state: ConnState;
  message?: string;
  latencyMs?: number;
  cols?: number;
  rows?: number;
  /** The node records the commands of this session (the command log, D-325). */
  recorded?: boolean;
  /** What the screen shows is kept as a recording (D-337). */
  recording?: boolean;
  /** Something to know while the session goes on, or why it ended. */
  notice?: Notice;
  /** What a command rule asks before the shell starts (D-336). */
  hold?: Hold;
}

export interface Notice {
  message: string;
  /** When the session will be ended (epoch ms). */
  endsAt?: number;
  /** More time can be asked for: an access window ends it, not an approval. */
  extend?: boolean;
}

export interface TerminalHandle {
  focus(): void;
  reconnect(): void;
  findNext(q: string): boolean;
  findPrevious(q: string): boolean;
  clearSearch(): void;
  clear(): void;
  copySelection(): Promise<void>;
  paste(): Promise<void>;
  /** Plain-text dump of the scrollback (for "Save transcript"). */
  transcript(): string;
}

/**
 * Messages on the per-session BroadcastChannel between the window that owns
 * the WebSocket and a pop-out window mirroring it.
 */
export type RelayMsg =
  | { type: "hello" }
  | { type: "snapshot"; data: string; status: PaneStatus }
  | { type: "out"; data: Uint8Array }
  | { type: "status"; status: PaneStatus }
  | { type: "in"; data: string }
  | { type: "resize"; cols: number; rows: number }
  | { type: "reconnect" }
  /** Pop-out → owner: the answer to a held shell. */
  | { type: "answer"; answer: HoldAnswer }
  /** Pop-out → owner: start again on the break-glass step. */
  | { type: "glass" }
  /** Pop-out → owner: put the session back in the dock (window closing). */
  | { type: "attach" }
  /** Pop-out → owner: end the session. */
  | { type: "terminate" }
  /** Owner → pop-out: the owner window is going away / session closed. */
  | { type: "gone"; reason: string };

export const relayName = (key: string) => `forge-term:${key}`;
