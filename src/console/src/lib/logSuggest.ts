// What the log search box offers while typing: names, then operators, then
// the values that name has in recent events.

import { BUILTINS, isBuiltin, type LogToken, tokenize, writeName, writeValue } from "./logQuery";

export interface PropertyFacet {
  name: string;
  kind: "text" | "number" | "bool" | "other";
  /** Events that have it. */
  count: number;
  values: { value: string; count: number }[];
}

export interface Suggestion {
  kind: "name" | "builtin" | "op" | "keyword" | "value";
  label: string;
  /** Muted text on the right. */
  detail?: string;
  /** What replaces the word at the caret. */
  insert: string;
}

export interface Suggestions {
  /** The part of the text a choice replaces. */
  from: number;
  to: number;
  title: string;
  items: Suggestion[];
}

const MAX = 40;
const nf = new Intl.NumberFormat();
const events = (n: number) => `${nf.format(n)} ${n === 1 ? "event" : "events"}`;

const op = (label: string, detail: string, insert = `${label} `): Suggestion => ({ kind: "op", label, detail, insert });
const EQUAL = [op("=", "is"), op("!=", "is not")];
const ORDER = [op(">", "more than"), op(">=", "at least"), op("<", "less than"), op("<=", "at most"), op("BETWEEN", "from … to …")];
const TEXT = [op("CONTAINS", "has this text, any case"), op("LIKE", "% any text, _ one character"), op("STARTS WITH", "begins with"), op("ENDS WITH", "ends with")];
const REST = [op("IN", "one of a list", "IN ("), op("IS NULL", "is missing"), op("IS NOT NULL", "is there")];

const word = (label: string, detail: string): Suggestion => ({ kind: "keyword", label, detail, insert: `${label} ` });

/** Times back from now, which keep their meaning in a saved search. */
const TIMES = [
  ["now() - 15m", "15 minutes ago"],
  ["now() - 1h", "an hour ago"],
  ["now() - 24h", "a day ago"],
  ["now() - 7d", "a week ago"],
  ["now()", "when the search runs"],
] as const;

/** Values of the built-in names: fixed ones, and names the caller sees. */
export type BuiltinValues = Partial<Record<string, readonly string[]>>;

const isWord = (t: LogToken | undefined, ...names: string[]) => t?.kind === "keyword" && names.includes(t.text.toUpperCase());

/** The name a value at token `i` belongs to. */
function nameBefore(tokens: LogToken[], i: number): string | undefined {
  for (let k = i; k >= 0; k--) {
    const t = tokens[k]!;
    if (t.kind === "name" || t.kind === "builtin") return t.text;
    if (isWord(t, "OR")) return undefined;
  }
  return undefined;
}

/** The bracket a caret after token `i` is in: a list of `IN`, a group, or none. */
function inside(tokens: LogToken[], i: number): "list" | "group" | undefined {
  let depth = 0;
  for (let k = i; k >= 0; k--) {
    const t = tokens[k]!;
    if (t.kind !== "bracket") continue;
    if (t.text === ")") depth++;
    else if (depth > 0) depth--;
    else return isWord(tokens[k - 1], "IN") ? "list" : "group";
  }
  return undefined;
}

/** What fits at `caret`; `undefined` when nothing does. */
export function suggest(text: string, caret: number, facets: PropertyFacet[], builtinValues: BuiltinValues): Suggestions | undefined {
  const tokens = tokenize(text);
  const at = tokens.findIndex((t) => t.from < caret && caret <= t.to && t.kind !== "bracket" && t.kind !== "comma" && !(t.kind === "op" && caret === t.to));
  const current = at >= 0 ? tokens[at] : undefined;
  // A finished string is not being typed any more.
  if (current?.quote && !current.open && caret === current.to) return undefined;
  const [from, to] = current ? [current.from, current.to] : [caret, caret];
  const typed = current ? text.slice(current.from, caret).replace(/^['"]/, "").toLowerCase() : "";
  const before = (at >= 0 ? at : tokens.filter((t) => t.to <= caret).length) - 1;
  const last = tokens[before];
  const pick = (title: string, all: Suggestion[]): Suggestions | undefined => {
    const label = (s: Suggestion) => s.label.toLowerCase().replace(/^@/, "");
    const needle = typed.replace(/^@/, "");
    const hits = all.filter((s) => label(s).includes(needle));
    hits.sort((a, b) => Number(label(b).startsWith(needle)) - Number(label(a).startsWith(needle)));
    // Nothing to offer once the word is complete.
    if (!hits.length || (needle && hits.length === 1 && hits[0]!.insert.trim() === text.slice(from, to))) return undefined;
    return { from, to, title, items: hits.slice(0, MAX) };
  };

  const names = (): Suggestion[] => {
    const own = facets.map((f): Suggestion => ({ kind: "name", label: f.name, detail: `${f.kind === "other" ? "list or object" : f.kind} · ${events(f.count)}`, insert: `${writeName(f.name)} ` }));
    const builtin = BUILTINS.map(([label, detail]): Suggestion => ({ kind: "builtin", label, detail, insert: `${label} ` }));
    return typed.startsWith("@") || (current && text[current.from] === "@") ? builtin : [...own, ...builtin];
  };
  const values = (name: string | undefined): Suggestions | undefined => {
    if (!name) return undefined;
    const key = name.toLowerCase();
    const own = facets.find((f) => f.name === name);
    const fixed = isBuiltin(key.startsWith("@") ? key : `@${key}`) ? builtinValues[key.replace(/^@/, "")] : undefined;
    const list = inside(tokens, before) === "list";
    const end = list ? "" : " ";
    const time = ([label, detail]: (typeof TIMES)[number]): Suggestion => ({ kind: "value", label, detail, insert: `${label}${end}` });
    if (/^@?(timestamp|ingested)$/.test(key) && !own) return pick("Times", TIMES.map(time));
    if (own?.values.length) {
      return pick(
        `Values of ${name} in recent events`,
        [...own.values.map((v): Suggestion => ({ kind: "value", label: v.value || "(empty)", detail: events(v.count), insert: `${writeValue(own.kind === "number" || own.kind === "bool" ? (own.kind === "bool" ? v.value === "true" : Number.isSafeInteger(Number(v.value)) || v.value.includes(".") ? Number(v.value) : v.value) : v.value)}${end}` })), ...(own.values.some((v) => /^\d{4}-\d\d-\d\d/.test(v.value)) ? TIMES.map(time) : [])],
      );
    }
    return fixed?.length ? pick(`Values of ${name}`, fixed.map((v) => ({ kind: "value", label: v, insert: `${writeValue(v)}${end}` }))) : undefined;
  };

  if (last?.kind === "op" || isWord(last, "LIKE", "ILIKE", "CONTAINS", "WITH", "BETWEEN")) return values(nameBefore(tokens, before));
  if (isWord(last, "AND") && isWord(tokens[before - 2], "BETWEEN")) return values(nameBefore(tokens, before));
  if ((last?.text === "(" && last.kind === "bracket") || last?.kind === "comma") {
    if (inside(tokens, before) === "list") return values(nameBefore(tokens, before));
    return pick("Names", [...names(), word("NOT", "turns the next condition around")]);
  }
  if (!last || isWord(last, "AND", "OR")) return pick("Names", [...names(), ...(typed ? [word("NOT", "turns the next condition around")] : [])]);
  if (isWord(last, "NOT") && !isWord(tokens[before - 1], "IS")) return pick("Names", names());

  // After a name that is known here: what to compare it with.
  const known = last.kind !== "string" && !isWord(last) && (isBuiltin(last.text) || facets.some((f) => f.name === last.text));
  const complete = last.kind === "string" || last.kind === "number" || last.kind === "constant" || last.text === ")" || isWord(last, "NULL") || tokens[before - 1]?.kind === "op";
  if (known && !complete) {
    const kind = facets.find((f) => f.name === last.text)?.kind;
    const key = last.text.toLowerCase();
    if (/^@(timestamp|ingested)$/.test(key)) return pick(`Compare ${last.text}`, [...ORDER, ...EQUAL]);
    if (key === "@level") return pick(`Compare ${last.text}`, [...EQUAL, ...ORDER, REST[0]!]);
    return pick(`Compare ${last.text}`, kind === "number" ? [...EQUAL, ...ORDER, ...REST] : kind === "bool" ? [...EQUAL, ...REST.slice(1)] : [...EQUAL, ...TEXT, ...REST, ...ORDER]);
  }

  // After a condition or a word.
  const joins = [word("AND", "both must hold"), word("OR", "either may hold")];
  return pick("Continue with", typed ? [...joins, ...names()] : joins);
}

/** The text and caret after choosing `s`. */
export function accept(text: string, at: Suggestions, s: Suggestion): { text: string; caret: number } {
  const rest = text.slice(at.to);
  const insert = s.insert.endsWith(" ") && /^\s/.test(rest) ? s.insert.slice(0, -1) : s.insert;
  const caret = at.from + insert.length + (insert === s.insert ? 0 : 1);
  return { text: text.slice(0, at.from) + insert + rest, caret };
}
