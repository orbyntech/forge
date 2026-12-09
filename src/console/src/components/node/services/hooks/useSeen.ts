import { useEffect, useRef, useState } from "react";

/** Fetch only once the element scrolls into view (`seen`); `visible` says whether it is in view now, for polling. */
export function useSeen<T extends Element>() {
  const ref = useRef<T>(null);
  const [seen, setSeen] = useState(false);
  const [visible, setVisible] = useState(false);
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    if (typeof IntersectionObserver === "undefined") {
      setSeen(true);
      setVisible(true);
      return;
    }
    const io = new IntersectionObserver((es) => {
      const on = es.some((e) => e.isIntersecting);
      setVisible(on);
      if (on) setSeen(true);
    });
    io.observe(el);
    return () => io.disconnect();
  }, []);
  return [ref, seen, visible] as const;
}
