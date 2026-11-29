import { useIsFetching } from "@tanstack/react-query";
import { useRouterState } from "@tanstack/react-router";
import { useEffect, useRef, useState } from "react";

/** Grace period before the bar appears, so instant switches don't flash it. */
const SHOW_DELAY_MS = 120;
/** How long the bar stays at 100% while it fades out. */
const FINISH_MS = 300;

/**
 * Thin accent bar across the top of the screen while a page switch is in
 * flight: the route's code chunk is loading, or a query is fetching data it
 * has never had. Background refetches of cached data don't count.
 */
export function RouteProgress() {
  const routing = useRouterState({ select: (s) => s.status === "pending" || s.isLoading });
  const firstLoads = useIsFetching({ predicate: (q) => q.state.status === "pending" });
  const busy = routing || firstLoads > 0;
  const [progress, setProgress] = useState(0);
  const [visible, setVisible] = useState(false);
  const timer = useRef<number | undefined>(undefined);

  useEffect(() => {
    window.clearTimeout(timer.current);

    if (busy) {
      // Start after a short grace period, then creep towards 90%.
      timer.current = window.setTimeout(() => {
        setVisible(true);
        setProgress((p) => Math.max(p, 0.08));
      }, SHOW_DELAY_MS);

      const creep = window.setInterval(() => setProgress((p) => (p === 0 ? 0 : p + (0.9 - p) * 0.08)), 200);

      return () => {
        window.clearTimeout(timer.current);
        window.clearInterval(creep);
      };
    }

    // Finish: jump to 100%, fade, then reset.
    setProgress((p) => (p === 0 ? 0 : 1));
    timer.current = window.setTimeout(() => {
      setVisible(false);
      setProgress(0);
    }, FINISH_MS);

    return () => window.clearTimeout(timer.current);
  }, [busy]);

  return (
    <div
      className="route-progress"
      role="progressbar"
      aria-hidden={!visible}
      aria-label="Loading page"
      data-visible={visible && progress > 0 ? "" : undefined}
    >
      <div className="route-progress-bar" style={{ transform: `scaleX(${progress})` }} />
    </div>
  );
}
