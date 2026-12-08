// Labels the file explorer shows for roots and Unix modes.
import type { FileRoot } from "../../api/files";

/** `rwxr-x---` for a Unix mode; empty when the node sent none. */
export const mode = (m?: number) =>
  m === undefined ? "" : [6, 3, 0].map((s) => ((m >> s) & 4 ? "r" : "-") + ((m >> s) & 2 ? "w" : "-") + ((m >> s) & 1 ? "x" : "-")).join("");

/** Root kinds in the order the root picker groups them. */
export const ROOT_GROUPS: [FileRoot["kind"], string][] = [
  ["node", "Node"],
  ["service", "Services"],
  ["container", "Containers"],
];

/** A root's full description, for tooltips. */
export const rootTitle = (r: FileRoot) => `${r.label} — ${r.container ? `${r.container.slice(0, 12)}:` : ""}${r.base}${r.read_only ? " (read-only)" : ""}`;

/** Option text: the label, plus the path's tail; same label and path twice gets the id too. */
export function rootOption(r: FileRoot, all: FileRoot[]): string {
  if (r.kind === "node") return r.label;
  const tail = r.base.length > 32 ? `…${r.base.slice(-31)}` : r.base;
  const twin = all.some((o) => o.id !== r.id && o.label === r.label && o.base === r.base);
  return `${r.label} · ${tail}${twin ? ` · ${r.id.slice(0, 7)}` : ""}`;
}
