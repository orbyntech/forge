import { useState } from "react";

/**
 * The time range from before the first zoom into a chart, for "Reset zoom".
 * `windowed`: the page shows a window with a start and an end. There is
 * nothing to go back to when that window was picked or came with a link.
 */
export function useUnzoomed<T>(windowed: boolean) {
  const [before, setBefore] = useState<T>();
  const unzoomed = windowed ? before : undefined;
  return {
    unzoomed,
    /** Call before a zoom, with the range the page shows now. */
    keep: (current: T) => setBefore(unzoomed ?? current),
    /** Call when the zoom is reset or another range is picked. */
    forget: () => setBefore(undefined),
  };
}
