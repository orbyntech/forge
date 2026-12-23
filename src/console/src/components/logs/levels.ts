import type { LogLevel } from "../../api/logs";

/** Level styling: the short tag and the mockup class (`lv-inf` …) that colours the stripe, chip and bar. */
export const LEVEL: Record<LogLevel, { short: string; cls: string; bar: string }> = {
  Verbose: { short: "VRB", cls: "lv-vrb", bar: "bg-faint/50" },
  Debug: { short: "DBG", cls: "lv-dbg", bar: "bg-faint" },
  Information: { short: "INF", cls: "lv-inf", bar: "bg-accent" },
  Warning: { short: "WRN", cls: "lv-wrn", bar: "bg-warn" },
  Error: { short: "ERR", cls: "lv-err", bar: "bg-bad" },
  Fatal: { short: "FTL", cls: "lv-ftl", bar: "bg-fatal" },
};
