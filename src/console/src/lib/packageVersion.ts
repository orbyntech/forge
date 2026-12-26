import type { Installation } from "../api/types";

/** The upstream part of a build: `5:29.10.2-1~noble` → `29.10.2`. */
export const upstream = (build: string) => build.replace(/^\d+:/, "").replace(/-[^-]*$/, "");

/**
 * The release a build is of, as version lists name it: `upstream` without the
 * marks of a repackaged source (`8.3.6~deb12u1` → `8.3.6`). Mirrors
 * `forge_catalog::versions::upstream`.
 */
export function release(build: string): string {
  const version = upstream(build);
  const end = version.search(/[+~]/);
  if (end < 0) return version;
  const rest = version.slice(end);
  const own = /^\+\d/.test(rest) || rest.toLowerCase().split(/[^a-z]+/).some((w) => PRERELEASE.has(w));
  return own ? version : version.slice(0, end);
}

const PRERELEASE = new Set(["alpha", "beta", "rc", "pre", "preview", "nightly", "snapshot", "dev", "milestone"]);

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

/** A catalog channel as a choice: `Newest of 17`, `Newest stable version`. */
export const channelLabel = (channel: string) =>
  /^\d/.test(channel) ? `Newest of ${channel}` : channel === "distro" ? "Newest of the distribution" : channel === "latest" ? "Newest version" : `Newest ${channel} version`;
