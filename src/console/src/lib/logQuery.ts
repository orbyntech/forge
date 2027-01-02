// The log search language, as the search box needs it: tokens to colour,
// conditions to add from a button, and a layout for long searches. The
// server parses and checks searches (`log_filter` in forge-core); this
// reading is lenient and never refuses anything.

type TokenKind = "name" | "builtin" | "op" | "keyword" | "text" | "string" | "number" | "constant" | "bracket" | "comma";

export interface LogToken {
  kind: TokenKind;
  from: number;
  to: number;
  /** The token without its quotes. */
  text: string;
  quote?: "'" | '"';
  /** A quoted string that is not closed yet. */
  open?: boolean;
}

/** The built-in fields of an event; written with an `@`. */
export const BUILTINS = [
  ["@Level", "Severity: @Level >= 'Warning'"],
  ["@Message", "The rendered message"],
  ["@MessageTemplate", "The message before its values are filled in"],
  ["@Exception", "The exception text"],
  ["@Timestamp", "When the event happened"],
  ["@Ingested", "When Forge stored it"],
  ["@Service", "The service's name"],
  ["@Environment", "The environment's name"],
  ["@Project", "The project's name"],
  ["@Node", "The node's name"],
  ["@Source", "ingest, container, journal, file, syslog or gelf"],
  ["@Stream", "stdout or stderr"],
  ["@Container", "The container's name"],
  ["@ContainerId", "The container's short id"],
  ["@Stack", "The stack's name"],
  ["@TraceId", "The trace the event belongs to"],
  ["@SpanId", "The span the event belongs to"],
  ["@EventType", "The 8 characters an event shows as its type"],
  ["@Properties", "All properties as text"],
] as const;

const builtinNames = new Set(BUILTINS.map(([n]) => n.toLowerCase()));
export const isBuiltin = (name: string) => builtinNames.has(name.toLowerCase());

const KEYWORDS = new Set(["AND", "OR", "NOT", "IN", "LIKE", "ILIKE", "CONTAINS", "STARTS", "ENDS", "WITH", "BETWEEN", "IS", "NULL"]);
const OPS = ["!=", "<>", "<=", ">=", "==", "=", "<", ">"];

type Raw = { t: "word" | "quoted" | "op" | "(" | ")" | ","; from: number; to: number; text: string; quote?: "'" | '"'; open?: boolean };

function lex(s: string): Raw[] {
  const out: Raw[] = [];
  let i = 0;
  while (i < s.length) {
    const c = s[i]!;
    if (/\s/.test(c)) {
      i++;
      continue;
    }
    const from = i;
    const value = out.at(-1)?.t === "op";
    if (c === "(" || c === ")" || (c === "," && !value)) {
      out.push({ t: c, from, to: ++i, text: c });
      continue;
    }
    if (c === "'" || c === '"') {
      let text = "";
      let open = true;
      i++;
      while (i < s.length) {
        if (c === '"' && s[i] === "\\" && i + 1 < s.length) {
          text += s[i + 1];
          i += 2;
        } else if (s[i] === c && s[i + 1] === c) {
          text += c;
          i += 2;
        } else if (s[i] === c) {
          open = false;
          i++;
          break;
        } else text += s[i++];
      }
      out.push({ t: "quoted", from, to: i, text, quote: c, open: open || undefined });
      continue;
    }
    const op = OPS.find((o) => s.startsWith(o, i));
    if (op) {
      i += op.length;
      out.push({ t: "op", from, to: i, text: op });
      continue;
    }
    let depth = 0;
    while (i < s.length && !/\s/.test(s[i]!)) {
      const d = s[i]!;
      if (value) {
        if (d === "(") depth++;
        else if (d === ")" && depth-- === 0) break;
      } else if (/^now$/i.test(s.slice(from, i)) && s.startsWith("()", i)) {
        // `now()` is one word anywhere, as in `BETWEEN now() - 2h AND now()`.
        i++;
      } else if ("(),=<>".includes(d) || (d === "!" && s[i + 1] === "=")) break;
      i++;
    }
    out.push({ t: "word", from, to: i, text: s.slice(from, i) });
  }
  return out;
}

const NAME = /^@?[\p{L}\p{N}_][\p{L}\p{N}_.-]*$/u;
const canBeName = (r: Raw | undefined) => !!r && (r.t === "quoted" ? r.quote === '"' : r.t === "word" && NAME.test(r.text) && /[\p{L}_]/u.test(r.text));

/** Splits a search into coloured parts. Spaces belong to no token. */
export function tokenize(s: string): LogToken[] {
  const raw = lex(s);
  const up = (r: Raw | undefined) => (r?.t === "word" ? r.text.toUpperCase() : "");
  const comparison = raw.some((r, i) => r.t === "op" && canBeName(raw[i - 1]));
  // In plain text only capitals are keywords, as on the server.
  const keyword = (r: Raw | undefined) => r?.t === "word" && KEYWORDS.has(up(r)) && (comparison || r.text === up(r));
  const predicate = (i: number) => {
    let r = raw[i];
    if (!keyword(r)) return false;
    if (up(r) === "NOT") r = raw[i + 1];
    if (!keyword(r)) return false;
    const k = up(r);
    return k === "IS" || k === "IN" || k === "LIKE" || k === "ILIKE" || k === "CONTAINS" || k === "BETWEEN" || k === "STARTS" || k === "ENDS";
  };
  const conditions = comparison || raw.some((_, i) => predicate(i));
  const isNow = (r: Raw | undefined) => r?.t === "word" && /^now\(\)$/i.test(r.text);
  const isSign = (r: Raw | undefined) => r?.t === "word" && /^[-+]$/.test(r.text);
  /** Part of a relative time: `now()`, `now()-1h`, or the span after it. */
  const relative = (i: number) => {
    const r = raw[i]!;
    if (r.t !== "word" || !conditions) return false;
    return /^now\(\)/i.test(r.text) || (/^[-+]/.test(r.text) && isNow(raw[i - 1])) || (isSign(raw[i - 1]) && isNow(raw[i - 2]));
  };
  return raw.map((r, i): LogToken => {
    const base = { from: r.from, to: r.to, text: r.text, quote: r.quote, open: r.open };
    if (r.t === "op") return { ...base, kind: "op" };
    if (r.t === "(" || r.t === ")") return { ...base, kind: "bracket" };
    if (r.t === ",") return { ...base, kind: "comma" };
    const prev = raw[i - 1];
    if (canBeName(r) && !(prev?.t === "op") && !keyword(r) && (raw[i + 1]?.t === "op" || predicate(i + 1))) return { ...base, kind: r.t === "word" && isBuiltin(r.text) ? "builtin" : "name" };
    if (r.t === "quoted") return { ...base, kind: "string" };
    if (keyword(r) && prev?.t !== "op") return { ...base, kind: "keyword" };
    if (relative(i)) return { ...base, kind: "constant" };
    if (/^-?\d+(\.\d+)?$/.test(r.text)) return { ...base, kind: "number" };
    if (prev?.t === "op" && /^(true|false|null)$/i.test(r.text)) return { ...base, kind: "constant" };
    return { ...base, kind: "text" };
  });
}

/** A name as it is written in a condition. */
export function writeName(name: string): string {
  const plain = /^@?[A-Za-z_][\w.-]*$/.test(name) && !KEYWORDS.has(name.toUpperCase());
  return plain ? name : `"${name.replace(/\\/g, "\\\\").replace(/"/g, '""')}"`;
}

/** A value as it is written in a condition. */
export function writeValue(v: unknown): string {
  if (typeof v === "number" || typeof v === "boolean") return String(v);
  return `'${(typeof v === "string" ? v : JSON.stringify(v)).replace(/'/g, "''")}'`;
}

/** The condition for "this property has this value". */
export function equals(name: string, v: unknown): string {
  if (v === null || v === undefined) return `${writeName(name)} IS NULL`;
  // Lists and objects are compared as text, which only `CONTAINS` does well.
  if (typeof v === "object") return `${writeName(name)} IS NOT NULL`;
  return `${writeName(name)} = ${writeValue(v)}`;
}

/** Whether `OR` occurs outside every bracket, so the search needs brackets before `AND` follows. */
function hasLooseOr(s: string): boolean {
  let depth = 0;
  return tokenize(s).some((t) => {
    if (t.kind === "bracket") depth += t.text === "(" ? 1 : -1;
    return depth === 0 && t.kind === "keyword" && t.text.toUpperCase() === "OR";
  });
}

/** `current AND condition`, with brackets where they are needed. Adding what is already there changes nothing. */
export function addCondition(current: string | undefined, condition: string): string {
  const now = current?.trim() ?? "";
  if (!now) return condition;
  if (now === condition || now.split(/\s+AND\s+/).includes(condition)) return now;
  const wrap = (s: string) => (hasLooseOr(s) ? `(${s})` : s);
  return `${wrap(now)} AND ${wrap(condition)}`;
}

/** The whole text as one phrase to find. */
export const asPhrase = (s: string) => `'${s.trim().replace(/'/g, "''")}'`;

/** Lays a long search out: one condition per line, brackets indented. */
export function layout(s: string): string {
  const tokens = tokenize(s);
  const lines: string[] = [];
  let line = "";
  let depth = 0;
  let between = false;
  let last: LogToken | undefined;
  const flush = () => {
    if (line.trim()) lines.push(line);
    line = "  ".repeat(depth);
  };
  tokens.forEach((t, i) => {
    const word = t.kind === "keyword" ? t.text.toUpperCase() : "";
    const list = t.text === "(" && last?.kind === "keyword" && last.text.toUpperCase() === "IN";
    const src = s.slice(t.from, t.to);
    if (t.kind === "bracket" && t.text === "(" && !list && !closesSoon(tokens, i)) {
      line += `${gap(line)}(`;
      depth++;
      flush();
    } else if (t.kind === "bracket" && t.text === ")" && opensLine(tokens, i)) {
      depth = Math.max(0, depth - 1);
      flush();
      line += ")";
    } else if ((word === "AND" && !between) || word === "OR") {
      flush();
      line += word;
    } else {
      const tight = t.kind === "comma" || src === ")" || (last?.text === "(" && last.kind === "bracket" && line.trimEnd().endsWith("("));
      line += tight ? src : gap(line) + src;
    }
    if (word === "BETWEEN") between = true;
    else if (word === "AND") between = false;
    last = t;
  });
  flush();
  return lines.join("\n");
}

const gap = (line: string) => (line.trim() ? " " : "");

/** The index of the bracket that closes the one at `i`. */
function closing(tokens: LogToken[], i: number): number {
  let depth = 0;
  for (let k = i; k < tokens.length; k++) {
    if (tokens[k]!.kind !== "bracket") continue;
    depth += tokens[k]!.text === "(" ? 1 : -1;
    if (depth === 0) return k;
  }
  return tokens.length;
}

/** A group without `AND` or `OR` stays on its line. */
const closesSoon = (tokens: LogToken[], i: number) => !tokens.slice(i, closing(tokens, i)).some((t) => t.kind === "keyword" && /^(and|or)$/i.test(t.text));

/** Whether the bracket at `i` closes a group that was laid out over lines. */
function opensLine(tokens: LogToken[], i: number): boolean {
  let depth = 0;
  for (let k = i; k >= 0; k--) {
    if (tokens[k]!.kind !== "bracket") continue;
    depth += tokens[k]!.text === ")" ? 1 : -1;
    if (depth === 0) {
      const before = tokens[k - 1];
      return !(before?.kind === "keyword" && before.text.toUpperCase() === "IN") && !closesSoon(tokens, k);
    }
  }
  return false;
}

/** The message of a refused search and the character it points at. */
export function searchError(message: string): { text: string; at: number } | undefined {
  const m = /^(.*) \(character (\d+)\)$/s.exec(message);
  return m ? { text: m[1]!, at: Number(m[2]) - 1 } : undefined;
}
