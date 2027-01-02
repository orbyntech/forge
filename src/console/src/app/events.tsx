import { createContext, useCallback, useContext, useEffect, useMemo, useState, type ReactNode } from "react";

import { type EventFeed, useEventFeed } from "../api/eventFeed";
import { type Unread, newestAt, unreadEvents } from "../lib/eventFeed";
import { usePref } from "./prefs";

interface EventsCtx extends EventFeed {
  open: boolean;
  setOpen: (o: boolean) => void;
  /** Failures and warnings since the panel was last open. */
  unread: Unread;
  /** Changes up to this server time are hidden; 0 hides nothing. */
  cleared: number;
  clear: () => void;
  restore: () => void;
  /** Show routine checks that went well. */
  background: boolean;
  setBackground: (on: boolean) => void;
}

const Ctx = createContext<EventsCtx | null>(null);

const toTime = (raw: string | null) => {
  const n = Number(raw);
  return Number.isFinite(n) && n > 0 ? n : 0;
};
const toFlag = (raw: string | null) => raw === "true";

/**
 * Holds the live events above the shell, so the panel, its openers and the
 * badge share one socket and an event does not re-render the open page.
 */
export function EventsProvider({ children }: { children: ReactNode }) {
  const [open, setOpen] = useState(false);
  const [background, setBackground] = usePref("forge.events.background", toFlag);
  const [seen, setSeen] = usePref("forge.events.seen", toTime);
  const [cleared, setCleared] = usePref("forge.events.cleared", toTime);
  const feed = useEventFeed(background);
  const { events } = feed;
  // Server time throughout: a browser clock that is off must not hide or repeat events.
  const newest = useMemo(() => newestAt(events), [events]);

  // Everything that arrives while the panel is open counts as seen.
  useEffect(() => {
    if (open && newest > seen) setSeen(newest);
  }, [open, newest, seen, setSeen]);

  const unread = useMemo(() => (open ? { count: 0, failed: false } : unreadEvents(events, Math.max(seen, cleared), background)), [open, events, seen, cleared, background]);
  const clear = useCallback(() => setCleared(newest), [setCleared, newest]);
  const restore = useCallback(() => setCleared(0), [setCleared]);

  return <Ctx.Provider value={{ ...feed, open, setOpen, unread, cleared, clear, restore, background, setBackground }}>{children}</Ctx.Provider>;
}

export function useEvents(): EventsCtx {
  const c = useContext(Ctx);
  if (!c) throw new Error("useEvents outside EventsProvider");
  return c;
}
