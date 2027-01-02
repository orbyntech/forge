import { ChevronDown } from "lucide-react";
import { useEffect, useRef, useState } from "react";

import { refreshNote, usePackageVersions, useRefreshPackageVersions } from "../../api/packageVersions";
import type { CatalogPackage } from "../../api/types";
import { errorText } from "../../app/toast";
import { channelLabel } from "../../lib/packageVersion";
import { choiceValue, preselect, type VersionChoice } from "../../lib/versionChoice";
import { useDebounced } from "../ui";
import { type PickerOption, VersionBadges, VersionPicker } from "./VersionPicker";

/**
 * Chooses the version of a package for `nodes`. It starts on the recommended
 * version and, while no list was read, on a catalog channel, so an install
 * works offline; a list nobody read yet is asked for once by itself.
 */
export function PackageVersionPicker({ id, pkg, nodes, nodeName, value, onChange }: { id?: string; pkg: CatalogPackage; nodes: string[]; nodeName: (id: string) => string; value: VersionChoice | undefined; onChange: (c: VersionChoice) => void }) {
  const [open, setOpen] = useState(false);
  const [search, setSearch] = useState("");
  const [prerelease, setPrerelease] = useState(false);
  const q = useDebounced(search.trim(), 250);
  const base = usePackageVersions({ id: pkg.id, nodes });
  const found = usePackageVersions({ id: pkg.id, nodes, q, prerelease });
  const refresh = useRefreshPackageVersions();
  const first = base.data?.pages[0];
  const settled = !base.isPending && !base.isPlaceholderData;

  // Until somebody chooses, follow what the list recommends.
  const chosen = value ? choiceValue(value) : undefined;
  useEffect(() => {
    if (!settled || (value && !value.auto)) return;
    const next = preselect(first?.versions ?? [], pkg.versions);
    if (next && choiceValue(next) !== chosen) onChange(next);
  }, [settled, first, pkg.versions, value, chosen, onChange]);

  // Ask once for lists that were never read.
  const asked = useRef("");
  const key = `${pkg.id}:${[...nodes].sort().join(",")}`;
  const unread = !!first && (first.source === "registry" ? first.checked_at === null : first.nodes.some((n) => !n.checked_at && !n.unsupported && n.exact));
  const { mutate, isPending } = refresh;
  useEffect(() => {
    if (!settled || !unread || isPending || asked.current === key) return;
    asked.current = key;
    mutate({ id: pkg.id, nodes });
  }, [settled, unread, isPending, key, mutate, pkg.id, nodes]);

  const pages = found.data?.pages ?? [];
  const page = pages[0];
  const versions = pages.flatMap((p) => p.versions);
  const channels: PickerOption[] = (first?.channels.length ? first.channels : pkg.versions)
    .map((c) => ({ key: `channel:${c}`, label: channelLabel(c), group: "Newest when it installs", hint: "Not held: updates outside Forge can move it" }))
    .filter((o) => o.label.toLowerCase().includes(q.toLowerCase()));
  const options: PickerOption[] = [
    ...versions.map((v): PickerOption => {
      const missing = first?.source === "registry" ? [] : nodes.filter((n) => !v.nodes.includes(n));
      return { key: `version:${v.version}`, label: v.version, group: v.line || v.channel, version: v, hint: missing.length ? `Not offered on ${missing.map(nodeName).join(", ")}` : undefined };
    }),
    ...channels,
  ];
  const pick = (o: PickerOption) => onChange(o.version ? { kind: "exact", version: o.version } : { kind: "channel", channel: o.key.slice("channel:".length) });

  return (
    <VersionPicker
      open={open}
      onOpenChange={(o) => {
        setOpen(o);
        if (o) setSearch("");
      }}
      trigger={
        <button
          type="button"
          id={id}
          aria-label={`Version: ${value ? (value.kind === "exact" ? value.version.version : channelLabel(value.channel)) : "none chosen"}`}
          className="flex min-h-8 w-full items-center gap-2 rounded-md border border-line bg-panel px-2.5 py-1 text-left text-sm-dense hover:border-faint/60 focus-visible:border-accent focus-visible:outline-2 focus-visible:outline-accent aria-expanded:border-accent"
        >
          <span className="flex min-w-0 flex-1 flex-wrap items-center gap-x-2 gap-y-0.5">
            {!value ? (
              <span className="text-faint">{settled ? "Choose a version" : "Loading versions…"}</span>
            ) : value.kind === "exact" ? (
              <>
                <span className="max-w-full truncate font-mono text-xs">{value.version.version}</span>
                <VersionBadges v={value.version} />
              </>
            ) : (
              <span className="truncate">{channelLabel(value.channel)}</span>
            )}
          </span>
          <ChevronDown className={`size-3.5 shrink-0 text-faint transition ${open ? "rotate-180" : ""}`} aria-hidden />
        </button>
      }
      options={options}
      selected={value && (value.kind === "exact" ? `version:${value.version.version}` : `channel:${value.channel}`)}
      onPick={pick}
      search={search}
      onSearch={setSearch}
      prerelease={prerelease}
      onPrerelease={setPrerelease}
      checkedAt={first?.checked_at ?? null}
      stale={first?.stale ?? false}
      sourceError={first?.error ?? null}
      failure={found.error}
      loading={found.isPending}
      total={page?.total ?? 0}
      onMore={found.hasNextPage ? () => void found.fetchNextPage() : undefined}
      loadingMore={found.isFetchingNextPage}
      onRefresh={() => mutate({ id: pkg.id, nodes })}
      refreshing={isPending}
      note={refresh.error ? errorText(refresh.error) : refreshNote(refresh.data)}
    />
  );
}
