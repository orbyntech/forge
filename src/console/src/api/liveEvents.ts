// The live-events WebSocket: server events invalidate the affected queries.
import { useEffect, useRef } from "react";
import { type QueryClient, type QueryKey, useQueryClient } from "@tanstack/react-query";

import { normEvent } from "../lib/liveEvent";
import { keys } from "./keys";
import type { LiveEvent } from "./types";

/**
 * Opens the events socket and keeps it open: after a drop it reconnects with
 * exponential backoff and full jitter, like the agents. Returns `close`,
 * which also cancels a pending reconnect. A message that is not an event is
 * ignored. `onStatus` hears every open and drop, so a caller can load what it
 * missed in between.
 */
export function connectLiveEvents(url: string, onEvent: (ev: LiveEvent) => void, onStatus?: (open: boolean) => void): () => void {
  let socket: WebSocket | undefined;
  let retry = 0;
  let closed = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const connect = () => {
    timer = undefined;
    if (closed) return;
    socket = new WebSocket(url);
    socket.onopen = () => {
      retry = 0;
      if (!closed) onStatus?.(true);
    };
    socket.onmessage = (m) => {
      let raw: unknown;
      try {
        raw = JSON.parse(m.data as string);
      } catch {
        return;
      }
      const ev = normEvent(raw);
      if (ev) onEvent(ev);
    };
    socket.onclose = () => {
      if (closed) return;
      onStatus?.(false);
      timer = setTimeout(connect, Math.random() * Math.min(30_000, 500 * 2 ** retry++));
    };
  };
  connect();
  return () => {
    closed = true;
    if (timer !== undefined) clearTimeout(timer);
    socket?.close();
  };
}

/** The queries a live event makes stale: an open job's own at once, the rest with the next flush. */
function staleKeys(ev: LiveEvent): { now: QueryKey[]; batched: QueryKey[] } {
  // An activity only tells what happened; the job or node event beside it refreshes the lists.
  if (ev.type === "activity") return { now: [], batched: [] };
  if (ev.type === "server") return { now: [], batched: [keys.servers, keys.server(ev.server_id), keys.clusters, keys.clusterRoutingAll] };
  const batched: QueryKey[] = [keys.jobs, keys.installationsAll, keys.services, keys.serviceAny];
  if (ev.kind === "app.action") batched.push(keys.clusterRoutingAll);
  if (ev.kind.startsWith("stack.")) batched.push(keys.stacks, keys.stack);
  if (ev.kind === "package.versions") batched.push(keys.packageVersionsAll);
  if (ev.kind === "node.bootstrap") batched.push(keys.onboardingNodes, keys.onboardingConsoleAll);
  return { now: [keys.job(ev.job_id), keys.steps(ev.job_id)], batched };
}

/** How long list refreshes wait for more events. */
const FLUSH_MS = 1000;

/**
 * Turns events into query refreshes. A job sends about four events, so the
 * lists refresh once per second at most: the first event starts the wait and
 * later ones do not extend it, or a busy rollout would never refresh them.
 * `stop` drops what still waits.
 */
export function createInvalidator(qc: Pick<QueryClient, "invalidateQueries">) {
  const waiting = new Map<string, QueryKey>();
  let timer: ReturnType<typeof setTimeout> | undefined;
  const flush = () => {
    timer = undefined;
    const due = [...waiting.values()];
    waiting.clear();
    for (const queryKey of due) void qc.invalidateQueries({ queryKey });
  };
  return {
    handle(ev: LiveEvent) {
      const { now, batched } = staleKeys(ev);
      for (const queryKey of now) void qc.invalidateQueries({ queryKey });
      for (const key of batched) waiting.set(JSON.stringify(key), key);
      timer ??= setTimeout(flush, FLUSH_MS);
    },
    stop() {
      if (timer !== undefined) clearTimeout(timer);
      timer = undefined;
      waiting.clear();
    },
  };
}

/** One WebSocket per tab; events invalidate the affected queries. */
export function useLiveEvents(enabled: boolean, onEvent?: (ev: LiveEvent) => void, onStatus?: (open: boolean) => void) {
  const qc = useQueryClient();
  const handler = useRef({ onEvent, onStatus });
  handler.current = { onEvent, onStatus };
  useEffect(() => {
    if (!enabled) return;
    const proto = location.protocol === "https:" ? "wss" : "ws";
    const invalidator = createInvalidator(qc);
    const close = connectLiveEvents(
      `${proto}://${location.host}/api/v1/events`,
      (ev) => {
        handler.current.onEvent?.(ev);
        invalidator.handle(ev);
      },
      (open) => handler.current.onStatus?.(open),
    );
    return () => {
      close();
      invalidator.stop();
    };
  }, [enabled, qc]);
}
