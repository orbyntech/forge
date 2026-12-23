import type { LogLevel } from "../../api/logs";

/** One line of a container's output, ready to show. */
export interface OutputLine {
  key: string;
  /** Epoch ms; unset when Docker sent no timestamp. */
  ts?: number;
  /** Only when the line itself names one. */
  level?: LogLevel;
  text: string;
}

const LEVELS: Record<string, LogLevel> = {
  TRACE: "Verbose",
  VERBOSE: "Verbose",
  DEBUG: "Debug",
  INFO: "Information",
  INFORMATION: "Information",
  NOTICE: "Information",
  WARN: "Warning",
  WARNING: "Warning",
  ERROR: "Error",
  FATAL: "Fatal",
  CRITICAL: "Fatal",
  PANIC: "Fatal",
};
const NAMES = Object.keys(LEVELS).join("|");
/** `level=warn`, `"level":"warn"`. */
const FIELD = new RegExp(`\\b(?:level|lvl|severity)"?\\s*[=:]\\s*"?(${NAMES})\\b`, "i");
/** An upper-case word near the start: `(INFO) …`, `[WARN] …`, `2026-01-01 ERROR …`. */
const WORD = new RegExp(`\\b(${NAMES})\\b`);
const STAMP = /^(\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2})(?:\.(\d{1,9}))?Z\s/;
// Terminal colour codes; the escape character is what is being matched.
// eslint-disable-next-line no-control-regex
const ANSI = /\u001b\[[0-9;]*m/g;

/** The level a line names, if it names one. */
export function levelOf(text: string): LogLevel | undefined {
  const m = FIELD.exec(text) ?? WORD.exec(text.slice(0, 80));
  return m?.[1] ? LEVELS[m[1].toUpperCase()] : undefined;
}

/** Docker's RFC 3339 timestamp at the start of a line, as decimal Unix seconds (nanosecond precision). */
export function lineTime(line: string): string | undefined {
  const m = STAMP.exec(line);
  if (!m) return undefined;
  const secs = Math.floor(Date.parse(`${m[1]}Z`) / 1000);
  return `${secs}.${(m[2] ?? "").padEnd(9, "0")}`;
}

/** Splits Docker's timestamp off a raw line and reads its level. */
export function parseLine(raw: string, key: string): OutputLine {
  const at = lineTime(raw);
  const text = (at ? raw.replace(STAMP, "") : raw).replace(ANSI, "");
  return { key, ts: at ? Number(at) * 1000 : undefined, level: levelOf(text), text };
}
