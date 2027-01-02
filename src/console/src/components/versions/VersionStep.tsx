import { TriangleAlert } from "lucide-react";

import { usePackageVersions } from "../../api/packageVersions";
import type { CatalogPackage, Installation } from "../../api/types";
import { channelLabel, versionLabel } from "../../lib/packageVersion";
import { AGENT_TOO_OLD, choiceChannel, choiceValue, installedProblems, newestForAll, nodeProblems, presentOn, type NodeProblem, type VersionChoice } from "../../lib/versionChoice";
import { PackageVersionPicker } from "./PackageVersionPicker";

/** The choice in a sentence: `17.7`, or `newest of 17`. */
export const choiceText = (c: VersionChoice) => (c.kind === "exact" ? c.version.version : channelLabel(c.channel).toLowerCase());

interface VersionFit {
  /** False while the lists for these nodes load. */
  ready: boolean;
  /** The nodes that cannot install the choice, and why. */
  problems: NodeProblem[];
  /** The chosen version, or the newest known one of the channel, gets no more fixes. */
  endOfLife: boolean;
  eol: string | null;
  /** What every chosen node can install when the choice does not fit: a channel while an agent is too old, else the newest version all offer. */
  suggestion?: VersionChoice;
}

/** Whether the chosen nodes can install the choice, from the current lists. */
export function useVersionFit(pkg: CatalogPackage | null, nodes: string[], choice: VersionChoice | undefined, installations: Installation[], enabled: boolean): VersionFit {
  const on = enabled && !!pkg && nodes.length > 0;
  const base = usePackageVersions({ id: pkg?.id ?? "", nodes }, on);
  // The chosen version again: a refresh or another node changes who offers it.
  const exact = choice?.kind === "exact" ? choice.version.version : "";
  const own = usePackageVersions({ id: pkg?.id ?? "", nodes, q: exact, prerelease: true }, on && !!exact);
  const list = base.data?.pages[0];
  const versions = list?.versions ?? [];
  const waiting = base.isPending || base.isPlaceholderData || (!!exact && (own.isPending || own.isPlaceholderData));
  if (!pkg || !choice || !on || waiting) return { ready: false, problems: [], endOfLife: false, eol: null };

  const now: VersionChoice = choice.kind === "exact" ? { ...choice, version: own.data?.pages[0]?.versions.find((v) => v.version === exact) ?? choice.version } : choice;
  const version = now.kind === "exact" ? now.version : versions.find((v) => v.channel === now.channel && !v.prerelease);
  const busy = installations.filter((i) => i.package === pkg.id && i.version === choiceChannel(now) && nodes.includes(i.server_id) && i.status.endsWith("ing"));
  const unable = (c: VersionChoice) => [...nodeProblems(c, list, nodes), ...installedProblems(c, list?.source, pkg, installations, nodes)];
  const problems = [...unable(now), ...busy.map((i) => ({ server_id: i.server_id, reason: `${pkg.name} is ${i.status} there now` }))];
  const shared = problems.length && list?.source === "node_repositories" ? newestForAll(versions, nodes) : undefined;
  return {
    ready: true,
    problems,
    endOfLife: version?.end_of_life ?? false,
    eol: version?.eol ?? null,
    suggestion: problems.some((p) => p.reason === AGENT_TOO_OLD)
      ? { kind: "channel", channel: choiceChannel(now) }
      : shared && shared.version !== choiceValue(now) && !unable({ kind: "exact", version: shared }).length
        ? { kind: "exact", version: shared }
        : undefined,
  };
}

/** Which chosen nodes cannot install the version and why, with a version that fits all of them. */
export function FitProblems({ choice, fit, nodeName, onChange }: { choice: VersionChoice; fit: VersionFit; nodeName: (id: string) => string; onChange?: (c: VersionChoice) => void }) {
  const { problems, suggestion } = fit;
  if (!problems.length) return null;
  return (
    <div role="alert" className="flex items-start gap-1.5 rounded-md bg-warn-soft px-2.5 py-2 text-xs text-warn">
      <TriangleAlert className="mt-px size-3.5 shrink-0" aria-hidden />
      <div className="min-w-0 space-y-1">
        <p className="font-medium">
          {choiceText(choice)} cannot be installed on {problems.length === 1 ? "one of the chosen nodes" : `${problems.length} of the chosen nodes`}:
        </p>
        <ul className="space-y-0.5">
          {problems.map((p) => (
            <li key={`${p.server_id}:${p.reason}`} className="break-words">
              <b>{nodeName(p.server_id)}</b>: {p.reason}
            </li>
          ))}
        </ul>
        <p>
          Choose another version, refresh the list, or leave out {problems.length === 1 ? "that node" : "those nodes"}.
          {suggestion && onChange && (
            <>
              {" "}
              <button type="button" className="font-medium underline" onClick={() => onChange(suggestion)}>
                Use {choiceText(suggestion)}
              </button>
              {suggestion.kind === "exact" ? ", the newest version all of them offer." : " instead: it installs with the present agents too, but is not held."}
            </>
          )}
        </p>
      </div>
    </div>
  );
}

/** The wizard's version step: the picker, whether the choice stays put, and what stands in its way. */
export function VersionStep({
  pkg,
  nodes,
  nodeName,
  installations,
  choice,
  onChange,
  fit,
  eolAccepted,
  onAcceptEol,
}: {
  pkg: CatalogPackage;
  nodes: string[];
  nodeName: (id: string) => string;
  installations: Installation[];
  choice: VersionChoice | undefined;
  onChange: (c: VersionChoice) => void;
  fit: VersionFit;
  eolAccepted: boolean;
  onAcceptEol: (v: boolean) => void;
}) {
  // Without a known version the server installs the chosen one, so only the others are repaired as they are.
  const repaired = choice ? presentOn(choice, pkg.id, installations, nodes).filter((i) => i.versions?.installed && !fit.problems.some((p) => p.server_id === i.server_id)) : [];
  return (
    <div className="space-y-3">
      <div className="space-y-1">
        <label htmlFor="install-version" className="block text-xs font-medium text-muted">
          Version
        </label>
        <PackageVersionPicker key={pkg.id} id="install-version" pkg={pkg} nodes={nodes} nodeName={nodeName} value={choice} onChange={onChange} />
        {choice && (
          <p className="text-xs text-muted">
            {choice.kind === "exact"
              ? "This exact version is installed and held in place: operating system updates outside Forge do not move it. Forge tells you when a newer one is out."
              : "Each node installs the newest version it knows. It is not held: operating system updates outside Forge can move it. Choose an exact version to keep it in place."}
          </p>
        )}
      </div>
      {choice && <FitProblems choice={choice} fit={fit} nodeName={nodeName} onChange={onChange} />}
      {choice && fit.endOfLife && (
        <div className="space-y-1.5 rounded-md bg-bad-soft px-2.5 py-2 text-xs text-bad">
          <p className="flex items-start gap-1.5">
            <TriangleAlert className="mt-px size-3.5 shrink-0" aria-hidden />
            <span>
              {pkg.name} {choiceText(choice)} is past its end of life{fit.eol ? ` (${fit.eol})` : ""}: the vendor no longer fixes security problems in it.
            </span>
          </p>
          <label className="flex items-center gap-2">
            <input type="checkbox" checked={eolAccepted} onChange={(e) => onAcceptEol(e.target.checked)} />
            Install it anyway
          </label>
        </div>
      )}
      {fit.ready && repaired.length > 0 && (
        <p className="text-xs text-muted">
          Already installed on {repaired.map((i) => `${nodeName(i.server_id)} (${versionLabel(i)})`).join(", ")}. Installing again repairs it with these settings and keeps its version.
        </p>
      )}
    </div>
  );
}
