// The top bar's fallback breadcrumb for a page that publishes none
// (`useCrumbs`): the route's nav label and a readable label for the next
// path segment. Pure; `Header` renders it.
import type { Crumb } from "./crumbs";
import { shortId } from "../lib/shortId";

const UUID_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

/** `Stacks` → `stack`: the nav label as one lowercase item. */
const singular = (label: string) => {
  const w = label.toLowerCase();
  return w.endsWith("s") && !w.endsWith("ss") ? w.slice(0, -1) : w;
};

/**
 * A path segment as a crumb label: `new` → `New stack`, `new-container` →
 * `New container`, `add` → `Add node`, an id → its first 8 characters (the
 * page should publish the name). Anything else is shown as decoded.
 */
export function segmentLabel(segment: string, parentLabel: string): string {
  let s = segment;
  try {
    s = decodeURIComponent(segment);
  } catch {
    // A malformed escape is shown as written.
  }
  if (s === "new" || s === "add") return `${s === "new" ? "New" : "Add"} ${singular(parentLabel)}`;
  const m = /^(new|add)-(.+)$/.exec(s);
  if (m) return `${m[1] === "new" ? "New" : "Add"} ${m[2]!.replace(/-/g, " ")}`;
  if (UUID_RE.test(s)) return shortId(s);
  return s;
}

/** The route's own crumbs when the page published none: its nav label, then the next segment. */
export function routeCrumbs(path: string, items: readonly { to: string; label: string }[]): Crumb[] {
  const best = items.filter((i) => (i.to === "/" ? path === "/" : path === i.to || path.startsWith(`${i.to}/`))).sort((a, b) => b.to.length - a.to.length)[0];
  if (!best) return [{ label: "Home" }];
  if (path === best.to) return [{ label: best.label }];
  const segment = path.slice(best.to.length + 1).split("/")[0] ?? "";
  return [{ label: best.label, to: best.to }, { label: segmentLabel(segment, best.label) }];
}
