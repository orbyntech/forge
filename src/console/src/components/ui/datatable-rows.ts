// The order of the shared table's rows and where its pages end. Pure, so it
// is unit tested. Used by `datatable.tsx` only.

/** Joins the keys of nested groups into one path. */
export const SEP = "\u0001";

/** What a row or group is sorted by. `null` comes last, whichever way round the sort is. */
export type SortValue = string | number | null;

/** How the groups themselves are sorted: `of` gives a group's value for the sorted column. */
interface GroupOrder<T> {
  of: (rows: T[], column: string | null) => SortValue;
  column: string | null;
}

const compare = (x: SortValue, y: SortValue, dir: number) => {
  if (x === null || y === null) return x === y ? 0 : x === null ? 1 : -1;
  return (x > y ? 1 : x < y ? -1 : 0) * dir;
};

/**
 * The rows sorted by `sort`. With `gkey` each group stays together and the sort
 * applies inside it; the groups follow their keys, or `order` when given.
 */
export function arrange<T>(rows: T[], sort: ((r: T) => SortValue) | undefined, dir: number, gkey: ((r: T) => string) | null, order: GroupOrder<T> | null): T[] {
  const sorted = sort ? [...rows].sort((a, b) => compare(sort(a), sort(b), dir)) : rows;
  if (!gkey) return sorted;
  const groups = new Map<string, T[]>();
  for (const r of sorted) {
    const k = gkey(r);
    const g = groups.get(k);
    if (g) g.push(r);
    else groups.set(k, [r]);
  }
  const value = new Map<string, SortValue>(order ? [...groups].map(([k, g]) => [k, order.of(g, order.column)]) : []);
  return [...groups]
    .sort(([a], [b]) => compare(value.get(a) ?? null, value.get(b) ?? null, dir) || a.localeCompare(b))
    .flatMap(([, g]) => g);
}

/** Page bounds. Nested: whole innermost groups packed up to the page size; a bigger group gets its own pages. */
export function pageBounds<T>(rows: T[], size: number, gkey: ((r: T) => string) | null): [number, number][] {
  const out: [number, number][] = [];
  if (!gkey) {
    for (let s = 0; s < rows.length; s += size) out.push([s, Math.min(rows.length, s + size)]);
  } else {
    const blocks: { k: string; s: number; e: number }[] = [];
    rows.forEach((r, i) => {
      const k = gkey(r);
      const last = blocks[blocks.length - 1];
      if (last && last.k === k) last.e = i + 1;
      else blocks.push({ k, s: i, e: i + 1 });
    });
    let cur: [number, number] | null = null;
    for (const b of blocks) {
      const n = b.e - b.s;
      if (n > size) {
        if (cur) out.push(cur);
        cur = null;
        for (let s = b.s; s < b.e; s += size) out.push([s, Math.min(b.e, s + size)]);
        continue;
      }
      if (cur && cur[1] - cur[0] + n > size) {
        out.push(cur);
        cur = null;
      }
      cur = cur ? [cur[0], b.e] : [b.s, b.e];
    }
    if (cur) out.push(cur);
  }
  if (!out.length) out.push([0, 0]);
  return out;
}
