// The events of the live panel: `/api/v1/events/recent` for what happened
// before the page opened or while the socket was down, and the socket for
// everything after. Both go into one list, merged by id.
import { useCallback, useEffect, useRef, useState } from "react";

import { mergeEvents, newestAt } from "../lib/eventFeed";
import { normEvents } from "../lib/liveEvent";
import { ApiError, get } from "./client";
import { useLiveEvents } from "./liveEvents";
import type { LiveEvent } from "./types";

const PAGE = 200;
/** Pages read to close a gap; together they fill the list. */
const MAX_PAGES = 3;
/** How long to wait for the socket before loading history without it. */
const SOCKET_WAIT_MS = 3000;

/**
 * Recent events, newest first. With `since`, reads older pages until they
 * reach what the browser already holds. A server without the endpoint has no
 * history: an empty list, not an error.
 */
export async function fetchRecentEvents(since: number, background: boolean): Promise<LiveEvent[]> {
  const all: LiveEvent[] = [];
  let before: number | undefined;
  for (let page = 0; page < MAX_PAGES; page++) {
    const q = new URLSearchParams({ limit: String(PAGE) });
    if (before) q.set("before", String(before));
    if (background) q.set("background", "true");
    let got: LiveEvent[];
    try {
      got = normEvents(await get<unknown>(`/api/v1/events/recent?${q}`));
    } catch (e) {
      if (e instanceof ApiError && e.status === 404) return all;
      throw e;
    }
    all.push(...got);
    const oldest = got.reduce((m, e) => Math.min(m, e.at), Infinity);
    // One ms of overlap, so a page that ends between two events of the same ms loses none.
    if (!since || got.length < PAGE || oldest <= since || oldest + 1 === before) break;
    before = oldest + 1;
  }
  return all;
}

export interface EventFeed {
  /** By start, oldest first. */
  events: LiveEvent[];
  /** The first history answer has not arrived yet. */
  loading: boolean;
  /** Why history could not be read; live events still arrive. */
  error: unknown;
  /** Reads history again. */
  reload: () => void;
  /** The socket dropped and is reconnecting. */
  offline: boolean;
}

/** Keeps the event list current for as long as it is mounted. `background` also loads the history of routine checks. */
export function useEventFeed(background: boolean): EventFeed {
  const [events, setEvents] = useState<LiveEvent[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<unknown>(null);
  const [offline, setOffline] = useState(false);
  const held = useRef(events);
  held.current = events;
  const asked = useRef(false);

  const load = useCallback(async () => {
    asked.current = true;
    try {
      const got = await fetchRecentEvents(newestAt(held.current), background);
      setEvents((cur) => mergeEvents(cur, got));
      setError(null);
    } catch (e) {
      setError(e);
    } finally {
      setLoading(false);
    }
  }, [background]);

  // History is read once the socket is open, so nothing falls between the two.
  useLiveEvents(
    true,
    useCallback((ev: LiveEvent) => setEvents((cur) => mergeEvents(cur, [ev])), []),
    (open) => {
      setOffline(!open);
      if (open) void load();
    },
  );

  useEffect(() => {
    if (asked.current) {
      void load();
      return;
    }
    const t = setTimeout(() => !asked.current && void load(), SOCKET_WAIT_MS);
    return () => clearTimeout(t);
  }, [load]);

  return { events, loading, error, reload: () => void load(), offline };
}
