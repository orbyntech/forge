import type { Installation } from "../api/types";

/** The upstream part of a build: `5:29.10.2-1~noble` → `29.10.2`. */
const upstream = (build: string) => build.replace(/^\d+:/, "").replace(/-[^-]*$/, "");

/**
 * What people read as an installation's version: the exact version first,
 * then the channel it follows (`29.10.2 (stable)`). A channel the version
 * already starts with (`17` of `17.7`) is left out; before the node reports
 * a version it is the channel alone. Mirrors `forge_catalog::versions::label`.
 */
export function versionLabel(i: Pick<Installation, "version" | "versions">): string {
  const running = i.versions?.running.trim().split(/\s+/)[0] ?? "";
  const exact = running || upstream(i.versions?.installed ?? "");
  if (!exact) return i.version;
  const rest = exact.startsWith(i.version) ? exact.slice(i.version.length) : undefined;
  return rest !== undefined && !/^\d/.test(rest) ? exact : `${exact} (${i.version})`;
}
