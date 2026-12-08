// The live-events WebSocket: server events invalidate the affected queries.
import { useEffect, useRef } from "react";
import { useQueryClient } from "@tanstack/react-query";

import { fleetKeys } from "./hooks";
import type { LiveEvent } from "./types";

/** One WebSocket per tab; events invalidate the affected queries. */
export function useLiveEvents(enabled: boolean, onEvent?: (ev: LiveEvent) => void) {
  const qc = useQueryClient();
  const handler = useRef(onEvent);
  handler.current = onEvent;
  useEffect(() => {
    if (!enabled) return;
    let socket: WebSocket | undefined;
    let retry = 0;
    let closed = false;
    const connect = () => {
      const proto = location.protocol === "https:" ? "wss" : "ws";
      socket = new WebSocket(`${proto}://${location.host}/api/v1/events`);
      socket.onopen = () => (retry = 0);
      socket.onmessage = (m) => {
        const ev = JSON.parse(m.data as string) as LiveEvent;
        handler.current?.(ev);
        if (ev.type === "job") {
          void qc.invalidateQueries({ queryKey: ["jobs"] });
          void qc.invalidateQueries({ queryKey: ["job", ev.job_id] });
          void qc.invalidateQueries({ queryKey: ["steps", ev.job_id] });
          void qc.invalidateQueries({ queryKey: ["installations"] });
          void qc.invalidateQueries({ queryKey: fleetKeys.services });
          void qc.invalidateQueries({ queryKey: fleetKeys.serviceAny });
          if (ev.kind === "app.action") void qc.invalidateQueries({ queryKey: ["cluster-routing"] });
          if (typeof ev.kind === "string" && ev.kind.startsWith("stack.")) {
            void qc.invalidateQueries({ queryKey: ["stacks"] });
            void qc.invalidateQueries({ queryKey: ["stack"] });
          }
          if (ev.kind === "node.bootstrap") {
            void qc.invalidateQueries({ queryKey: ["onboarding-nodes"] });
            void qc.invalidateQueries({ queryKey: ["onboarding-console"] });
          }
        } else {
          void qc.invalidateQueries({ queryKey: ["servers"] });
          void qc.invalidateQueries({ queryKey: ["server", ev.server_id] });
          void qc.invalidateQueries({ queryKey: ["clusters"] });
          void qc.invalidateQueries({ queryKey: ["cluster-routing"] });
        }
      };
      socket.onclose = () => {
        if (closed) return;
        // Exponential backoff with full jitter, like the agents.
        setTimeout(connect, Math.random() * Math.min(30_000, 500 * 2 ** retry++));
      };
    };
    connect();
    return () => {
      closed = true;
      socket?.close();
    };
  }, [enabled, qc]);
}
