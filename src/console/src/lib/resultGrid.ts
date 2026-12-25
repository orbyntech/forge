// The rows of a query as a grid: what is selected, and its text for the
// clipboard or a file.

type Cell = string | null;

export interface GridPos {
  row: number;
  col: number;
}

/** A block of cells from the one it started on to the one it reaches. */
export interface GridRange {
  from: GridPos;
  to: GridPos;
}

interface GridBounds {
  top: number;
  left: number;
  /** Last row and column, included. */
  bottom: number;
  right: number;
}

export interface GridData {
  columns: string[];
  rows: Cell[][];
}

export type GridFormat = "csv" | "txt" | "json";

export const boundsOf = ({ from, to }: GridRange): GridBounds => ({
  top: Math.min(from.row, to.row),
  left: Math.min(from.col, to.col),
  bottom: Math.max(from.row, to.row),
  right: Math.max(from.col, to.col),
});

/** The selected part of `data`, with its column names. */
export function sliceGrid(data: GridData, b: GridBounds): GridData {
  return { columns: data.columns.slice(b.left, b.right + 1), rows: data.rows.slice(b.top, b.bottom + 1).map((r) => r.slice(b.left, b.right + 1)) };
}

const quoted = (v: string) => `"${v.replace(/"/g, '""')}"`;

/**
 * Log text can come from anyone, and a spreadsheet runs a cell that starts
 * like a formula, so such a cell gets a leading `'`; numbers stay numbers.
 */
const inert = (v: string) => (/^[=+\-@\t\r]/.test(v) && !/^[+-]?(\d+\.?\d*|\.\d+)(e[+-]?\d+)?$/i.test(v) ? `'${v}` : v);

/** One CSV field: NULL is an empty field, an empty text is `""`. */
function csvField(v: Cell): string {
  if (v === null) return "";
  const safe = inert(v);
  return safe === "" || /[",\r\n]/.test(safe) ? quoted(safe) : safe;
}

/** One field of tab-separated text, quoted as spreadsheets do when they copy. */
function txtField(v: Cell): string {
  const safe = inert(v ?? "");
  return /^"|[\t\r\n]/.test(safe) ? quoted(safe) : safe;
}

/** Column names that repeat get a number, so a JSON object keeps every value. */
function uniqueNames(names: string[]): string[] {
  const seen = new Set<string>();

  return names.map((name) => {
    let unique = name;
    for (let n = 2; seen.has(unique); n++) unique = `${name}_${n}`;
    seen.add(unique);
    return unique;
  });
}

/** `data` as text. `header`: with the column names (JSON always has them). */
export function gridText(data: GridData, format: GridFormat, header: boolean): string {
  if (format === "json") {
    const names = uniqueNames(data.columns);
    return JSON.stringify(
      data.rows.map((r) => Object.fromEntries(names.map((n, i) => [n, r[i] ?? null]))),
      null,
      2,
    );
  }

  const [field, sep, end] = format === "csv" ? ([csvField, ",", "\r\n"] as const) : ([txtField, "\t", "\n"] as const);
  return [...(header ? [data.columns] : []), ...data.rows].map((r) => r.map(field).join(sep)).join(end);
}

/** Moves a position by rows and columns, inside a grid of this size. */
export const moveIn = (p: GridPos, rows: number, cols: number, size: { rows: number; cols: number }): GridPos => ({
  row: Math.min(size.rows - 1, Math.max(0, p.row + rows)),
  col: Math.min(size.cols - 1, Math.max(0, p.col + cols)),
});

/** Column widths in pixels that fit the names and the first rows, within reason. */
export function columnWidths(data: GridData): number[] {
  const sample = data.rows.slice(0, 100);
  return data.columns.map((name, c) => {
    const longest = sample.reduce((n, r) => Math.max(n, (r[c] ?? "NULL").length), name.length + 1);
    return Math.min(320, Math.max(56, Math.ceil(longest * 7) + 18));
  });
}
