// What somebody chose to install, and whether the chosen nodes can install it.
import type { ListedVersion, NodeVersionState, PackageVersionList } from "../api/packageVersions";
import type { Installation } from "../api/types";
import { release } from "./packageVersion";

/** One exact version, or a catalog channel: the newest version the node knows of it. */
export type VersionChoice = { kind: "exact"; version: ListedVersion; auto?: boolean } | { kind: "channel"; channel: string; auto?: boolean };

/** What the install request names. */
export const choiceValue = (c: VersionChoice) => (c.kind === "exact" ? c.version.version : c.channel);
/** The catalog channel the installation is kept under. */
export const choiceChannel = (c: VersionChoice) => (c.kind === "exact" ? c.version.channel : c.channel);

/**
 * The choice before anybody chose: the recommended version, else the newest
 * release still supported, else the first channel, which installs without a list.
 */
export function preselect(versions: readonly ListedVersion[], channels: readonly string[]): VersionChoice | undefined {
  const version = versions.find((v) => v.recommended) ?? newestSupported(versions);
  if (version) return { kind: "exact", version, auto: true };
  const channel = channels[0];
  return channel === undefined ? undefined : { kind: "channel", channel, auto: true };
}

const newestSupported = (versions: readonly ListedVersion[]) => versions.find((v) => !v.prerelease && !v.end_of_life);

/** The newest supported release that every node of `ids` offers. */
export const newestForAll = (versions: readonly ListedVersion[], ids: readonly string[]) =>
  versions.find((v) => !v.prerelease && !v.end_of_life && ids.every((id) => v.nodes.includes(id)));

/** Such a node still installs the newest version of a channel. */
export const AGENT_TOO_OLD = "Update the agent to install an exact version";

export interface NodeProblem {
  server_id: string;
  reason: string;
}

/** The nodes of `ids` that cannot install the choice, each with why. */
export function nodeProblems(choice: VersionChoice, list: Pick<PackageVersionList, "source" | "nodes"> | undefined, ids: readonly string[]): NodeProblem[] {
  const state = new Map((list?.nodes ?? []).map((n) => [n.server_id, n]));
  return ids.flatMap((id) => {
    const reason = problem(choice, list?.source, state.get(id), id);
    return reason ? [{ server_id: id, reason }] : [];
  });
}

/** The installations on `ids` that installing the choice again would touch. */
export const presentOn = (choice: VersionChoice, pkg: string, installations: readonly Installation[], ids: readonly string[]) =>
  installations.filter((i) => i.package === pkg && i.version === choiceChannel(choice) && i.status === "installed" && ids.includes(i.server_id));

/**
 * The nodes that have another version than the exact one chosen. Installing
 * again keeps the version that is there, so the server refuses these.
 */
export function installedProblems(
  choice: VersionChoice,
  source: PackageVersionList["source"] | undefined,
  pkg: { id: string; name: string },
  installations: readonly Installation[],
  ids: readonly string[],
): NodeProblem[] {
  if (choice.kind === "channel") return [];
  return presentOn(choice, pkg.id, installations, ids).flatMap((i) => {
    const build = i.versions?.installed ?? "";
    // The version of an image is its whole tag.
    const there = source === "registry" ? build : release(build);
    if (!there || there === choice.version.version || build === choice.version.version) return [];
    return [{ server_id: i.server_id, reason: `${pkg.name} ${there} is installed there; update it instead` }];
  });
}

function problem(choice: VersionChoice, source: PackageVersionList["source"] | undefined, node: NodeVersionState | undefined, id: string): string | null {
  if (node?.unsupported) return node.unsupported;
  // A channel needs neither a list nor a new agent, and every node with Docker can pull an image.
  if (choice.kind === "channel") return null;
  if (node && !node.exact) return AGENT_TOO_OLD;
  if (source === "registry" || choice.version.nodes.includes(id)) return null;
  if (!node?.checked_at) return node?.error ? `its version list could not be read: ${node.error}` : "its version list has not been read yet";
  return `its package repositories do not offer ${choice.version.version}`;
}
