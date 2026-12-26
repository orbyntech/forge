import * as Popover from "@radix-ui/react-popover";
import { Check, Loader2, RefreshCw, Search } from "lucide-react";
import { type KeyboardEvent, type ReactElement, type ReactNode, useEffect, useId, useRef, useState } from "react";

import type { ListedVersion } from "../../api/packageVersions";
import { errorText } from "../../app/toast";
import { Badge, Switch, ago, time } from "../ui";

/** One row: a listed version, or a catalog channel (`version` absent). */
export interface PickerOption {
  key: string;
  label: string;
  group: string;
  version?: ListedVersion;
  /** A muted second line, such as which nodes do not offer it. */
  hint?: string;
}

interface VersionPickerProps {
  /** The button that opens the list. */
  trigger: ReactElement;
  open: boolean;
  onOpenChange: (o: boolean) => void;
  options: PickerOption[];
  /** `key` of the chosen option. */
  selected?: string;
  onPick: (o: PickerOption) => void;
  search: string;
  onSearch: (q: string) => void;
  prerelease: boolean;
  onPrerelease: (v: boolean) => void;
  checkedAt: number | null;
  stale: boolean;
  /** Why the source could not be read the last time. */
  sourceError: string | null;
  /** The list itself could not be loaded. */
  failure: unknown;
  /** What to do while there is no list, said below the reason. */
  without?: string;
  loading: boolean;
  /** How many versions match in all. */
  total: number;
  onMore?: () => void;
  loadingMore?: boolean;
  onRefresh: () => void;
  refreshing: boolean;
  /** What the last refresh had to say. */
  note?: string;
  /** More controls beside the pre-releases switch. */
  extra?: ReactNode;
}

/** Latest, recommended, LTS, pre-release and end-of-life chips of a version. */
export function VersionBadges({ v }: { v: ListedVersion }) {
  return (
    <>
      {v.recommended && <Badge tone="accent">Recommended</Badge>}
      {v.latest && <Badge tone="ok">Latest</Badge>}
      {v.lts && <Badge>LTS</Badge>}
      {v.prerelease && <Badge tone="warn">Pre-release</Badge>}
      {v.end_of_life && (
        <span title={v.eol ? `No more fixes since ${v.eol}` : "Gets no more fixes"}>
          <Badge tone="bad">End of life</Badge>
        </span>
      )}
    </>
  );
}

/** Options in runs of the same group, in the order they came. */
function grouped(options: PickerOption[]): { group: string; items: { o: PickerOption; i: number }[] }[] {
  const out: { group: string; items: { o: PickerOption; i: number }[] }[] = [];
  options.forEach((o, i) => {
    const last = out[out.length - 1];
    if (last?.group === o.group) last.items.push({ o, i });
    else out.push({ group: o.group, items: [{ o, i }] });
  });
  return out;
}

/**
 * The searchable version list, in the style of `SearchSelect`: newest first
 * by release line, with the age of the list, a refresh and pre-releases.
 * Searching happens on the server; the owner passes the results in. Keys in
 * the search box: ↑/↓ move, Enter picks, Esc closes; Tab reaches the rest.
 */
export function VersionPicker(p: VersionPickerProps) {
  const [active, setActive] = useState(-1);
  const list = useRef<HTMLDivElement>(null);
  const id = useId();
  const { open, options } = p;
  const at = active < options.length ? active : options.length - 1;

  // Start on the chosen version. Not when options change: a page that loads must not move the cursor.
  useEffect(() => {
    if (open) setActive(options.findIndex((o) => o.key === p.selected));
    // eslint-disable-next-line react-hooks/exhaustive-deps -- only when the list opens
  }, [open]);
  useEffect(() => {
    list.current?.querySelector(`[data-i="${active}"]`)?.scrollIntoView({ block: "nearest" });
  }, [active, open]);

  const pick = (o: PickerOption) => {
    p.onOpenChange(false);
    p.onPick(o);
  };
  const onKey = (e: KeyboardEvent) => {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      if (options.length) setActive(e.key === "ArrowDown" ? (at + 1) % options.length : at <= 0 ? options.length - 1 : at - 1);
    } else if (e.key === "Enter") {
      e.preventDefault();
      const o = options[at];
      if (o) pick(o);
    }
  };

  const age = p.checkedAt ? `checked ${ago(p.checkedAt)}` : p.loading ? "loading…" : "not read yet";
  const why = [p.checkedAt ? time(p.checkedAt) : "", p.sourceError ? `Last try failed: ${p.sourceError}` : ""].filter(Boolean).join("\n");

  return (
    <Popover.Root open={open} onOpenChange={p.onOpenChange}>
      <Popover.Trigger asChild>{p.trigger}</Popover.Trigger>
      <Popover.Portal>
        <Popover.Content
          align="start"
          sideOffset={4}
          collisionPadding={8}
          aria-label="Versions"
          style={{ width: "min(max(var(--radix-popover-trigger-width), 400px), calc(100vw - 16px))", maxHeight: "var(--radix-popover-content-available-height)" }}
          className="z-[100] flex flex-col overflow-hidden rounded-md border border-line bg-panel text-sm-dense shadow-[var(--shadow-pop)]"
        >
          <div className="flex shrink-0 items-center gap-1.5 border-b border-line px-2.5">
            <Search className="size-3.5 shrink-0 text-faint" aria-hidden />
            <input
              autoFocus
              data-bare
              role="combobox"
              aria-expanded
              aria-controls={`${id}-list`}
              aria-activedescendant={at >= 0 ? `${id}-${at}` : undefined}
              aria-label="Search versions"
              value={p.search}
              onChange={(e) => (p.onSearch(e.target.value), setActive(e.target.value.trim() ? 0 : -1))}
              onKeyDown={onKey}
              placeholder="Search, for example 17."
              spellCheck={false}
              className="h-8 w-full min-w-0 bg-transparent text-sm-dense outline-none placeholder:text-faint"
            />
          </div>
          <div className="flex shrink-0 items-center gap-2 border-b border-line px-2.5 py-1 text-xs">
            <span className={`min-w-0 flex-1 truncate ${p.stale ? "text-warn" : "text-muted"}`} title={why || undefined}>
              {p.stale && "old list · "}
              {age}
              {p.stale && p.sourceError && <span className="sr-only">. Last try failed: {p.sourceError}</span>}
            </span>
            <button
              type="button"
              disabled={p.refreshing}
              onClick={p.onRefresh}
              className="inline-flex shrink-0 items-center gap-1 rounded px-1.5 py-0.5 text-muted hover:bg-panel-2 hover:text-fg focus-visible:outline-2 focus-visible:outline-accent disabled:opacity-60"
            >
              <RefreshCw className={`size-3.5 ${p.refreshing ? "animate-spin" : ""}`} aria-hidden /> {p.refreshing ? "Reading…" : "Refresh"}
            </button>
          </div>
          {p.note && !p.refreshing && <p className="shrink-0 border-b border-line px-2.5 py-1 text-xs text-warn">{p.note}</p>}
          <p role="status" className="sr-only">
            {p.loading ? "Loading versions" : `${p.total} versions`}
          </p>
          <div ref={list} id={`${id}-list`} role="listbox" aria-label="Versions" className="max-h-72 min-h-0 overflow-y-auto py-1">
            {grouped(options).map((g) => (
              <div key={`${g.group}:${g.items[0]?.i ?? 0}`} role="group" aria-label={g.group}>
                <div className="px-2.5 pt-1.5 pb-0.5 text-2xs font-semibold tracking-wide text-faint uppercase">{g.group}</div>
                {g.items.map(({ o, i }) => (
                  <div
                    key={o.key}
                    id={`${id}-${i}`}
                    data-i={i}
                    role="option"
                    aria-selected={o.key === p.selected}
                    onMouseEnter={() => setActive(i)}
                    onMouseDown={(e) => e.preventDefault()}
                    onClick={() => pick(o)}
                    className={`cursor-pointer py-1.5 pr-2.5 pl-4 ${i === at ? "bg-accent-soft" : ""}`}
                  >
                    <div className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-0.5">
                      <span className={`max-w-full truncate ${o.version ? "font-mono text-xs" : ""}`} title={o.label}>
                        {o.label}
                      </span>
                      {o.version && <VersionBadges v={o.version} />}
                      <span className="ml-auto flex shrink-0 items-center gap-1.5 font-mono text-2xs text-faint tabular-nums">
                        {o.version?.released_at && <span title="Release date">{o.version.released_at}</span>}
                        {o.key === p.selected && <Check className="size-3.5 text-accent" aria-hidden />}
                      </span>
                    </div>
                    {o.hint && <div className="truncate text-xs text-muted" title={o.hint}>{o.hint}</div>}
                  </div>
                ))}
              </div>
            ))}
            {p.loading ? (
              <p className="flex items-center gap-1.5 px-2.5 py-2 text-faint">
                <Loader2 className="size-3.5 animate-spin" aria-hidden /> Loading versions…
              </p>
            ) : p.failure ? (
              <p className="px-2.5 py-2 text-xs break-words text-bad">{errorText(p.failure)}</p>
            ) : p.total === 0 && p.search.trim() ? (
              <p className="px-2.5 py-2 text-faint">No version matches</p>
            ) : p.total === 0 ? (
              <p className="px-2.5 py-2 text-xs break-words text-muted">
                {p.refreshing ? "Reading the list. This can take a minute." : p.sourceError ? `The list could not be read: ${p.sourceError}` : "No versions listed yet. Refresh to read them."}
              </p>
            ) : null}
            {p.without && !p.loading && !p.search.trim() && (!!p.failure || p.total === 0) && <p className="px-2.5 pb-2 text-xs text-muted">{p.without}</p>}
          </div>
          {p.onMore && (
            <button type="button" disabled={p.loadingMore} onClick={p.onMore} className="shrink-0 border-t border-line px-2.5 py-1.5 text-left text-xs text-accent hover:bg-panel-2 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-accent disabled:opacity-60">
              {p.loadingMore ? "Loading…" : `Load more (${p.total} in all)`}
            </button>
          )}
          <div className="flex shrink-0 flex-wrap items-center gap-x-4 gap-y-1.5 border-t border-line px-2.5 py-1.5">
            <Switch checked={p.prerelease} onChange={p.onPrerelease} label={<span className="text-xs">Show pre-releases</span>} />
            {p.extra}
          </div>
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}
