import { useEffect, useState } from "react";

import { containerCall } from "../../api/hooks";
import { errorText } from "../../app/toast";
import { lineTime, parseLine, type OutputLine } from "./logLines";

/** Most lines kept in the browser. */
const MAX = 20_000;

/**
 * A container's output read from its node, oldest first. While `follow` is on
 * it polls for lines after the last timestamp seen, so it keeps going across
 * stop, start and restart.
 */
export function useLiveLines(server: string, containerId: string, tail: number, follow: boolean) {
  const [state, setState] = useState<{ lines: OutputLine[]; error?: string; loading: boolean }>({ lines: [], loading: true });

  useEffect(() => {
    let stop = false;
    let cursor: string | undefined;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let seq = 0;

    const tick = async (first: boolean) => {
      try {
        const r = await containerCall<{ logs?: string | null }>(server, { op: "logs", id: containerId, tail: first ? tail : 5000, since: first ? undefined : cursor });
        if (stop) return;
        if (r.result) {
          let got = (r.result.logs ?? "").split("\n").filter((l) => l.length > 0);
          // `since` is inclusive: drop lines at or before the cursor.
          if (!first && cursor) got = got.filter((l) => (lineTime(l) ?? "") > (cursor as string));
          cursor = [...got].reverse().map(lineTime).find(Boolean) ?? cursor;
          const lines = got.map((l) => parseLine(l, String(seq++)));
          setState((prev) => ({ lines: first ? lines : lines.length ? [...prev.lines, ...lines].slice(-MAX) : prev.lines, loading: false }));
        } else setState((prev) => ({ ...prev, loading: false, error: r.error ?? "The node returned no logs" }));
      } catch (e) {
        if (!stop) setState((prev) => ({ ...prev, loading: false, error: errorText(e) }));
      }
      if (!stop && follow) timer = setTimeout(() => void tick(!cursor), 2000);
    };

    setState((prev) => ({ ...prev, loading: true }));
    void tick(true);
    return () => {
      stop = true;
      if (timer) clearTimeout(timer);
    };
  }, [server, containerId, tail, follow]);

  return state;
}
