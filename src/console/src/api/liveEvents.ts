// The live-events WebSocket: server events invalidate the affected queries.
import { useEffect, useRef } from "react";
import { type QueryClient, useQueryClient } from "@tanstack/react-query";

import type { LiveEvent } from "./types";
import { keys } from "./keys";

/**
 * Opens the events socket and keeps it open: after a drop it reconnects with
 * exponential backoff and full jitter, like the agents. Returns `close`,
 * which also cancels a pending reconnect. A message that is not valid JSON
 * is ignored.
 */
export function connectLiveEvents(url: string, onEvent: (ev: LiveEvent) => void): () => void {
  let socket: WebSocket | undefined;
  let retry = 0;
  let closed = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const connect = () => {
    timer = undefined;
    if (closed) return;
    socket = new WebSocket(url);
    socket.onopen = () => (retry = 0);
    socket.onmessage = (m) => {
      let ev: LiveEvent;
      try {
        ev = JSON.parse(m.data as string) as LiveEvent;
      } catch {
        return;
      }
      onEvent(ev);
    };
    socket.onclose = () => {
      if (closed) return;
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

/** The queries a live event makes stale. */
function invalidateFor(qc: QueryClient, ev: LiveEvent) {
  if (ev.type === "job") {
    void qc.invalidateQueries({ queryKey: keys.jobs });
    void qc.invalidateQueries({ queryKey: keys.job(ev.job_id) });
    void qc.invalidateQueries({ queryKey: keys.steps(ev.job_id) });
    void qc.invalidateQueries({ queryKey: keys.installationsAll });
    void qc.invalidateQueries({ queryKey: keys.services });
    void qc.invalidateQueries({ queryKey: keys.serviceAny });
    if (ev.kind === "app.action") void qc.invalidateQueries({ queryKey: keys.clusterRoutingAll });
    if (typeof ev.kind === "string" && ev.kind.startsWith("stack.")) {
      void qc.invalidateQueries({ queryKey: keys.stacks });
      void qc.invalidateQueries({ queryKey: keys.stack });
    }
    if (ev.kind === "node.bootstrap") {
      void qc.invalidateQueries({ queryKey: keys.onboardingNodes });
      void qc.invalidateQueries({ queryKey: keys.onboardingConsoleAll });
    }
  } else {
    void qc.invalidateQueries({ queryKey: keys.servers });
    void qc.invalidateQueries({ queryKey: keys.server(ev.server_id) });
    void qc.invalidateQueries({ queryKey: keys.clusters });
    void qc.invalidateQueries({ queryKey: keys.clusterRoutingAll });
  }
}

/** One WebSocket per tab; events invalidate the affected queries. */
export function useLiveEvents(enabled: boolean, onEvent?: (ev: LiveEvent) => void) {
  const qc = useQueryClient();
  const handler = useRef(onEvent);
  handler.current = onEvent;
  useEffect(() => {
    if (!enabled) return;
    const proto = location.protocol === "https:" ? "wss" : "ws";
    return connectLiveEvents(`${proto}://${location.host}/api/v1/events`, (ev) => {
      handler.current?.(ev);
      invalidateFor(qc, ev);
    });
  }, [enabled, qc]);
}
