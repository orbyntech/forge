// What the tabs of the command log share: the filter bar, the pager, and
// what stands in place of the table.
import { Loader2, ScrollText, SearchX } from "lucide-react";
import type { ReactNode } from "react";

import { AUDIT_RANGES } from "../../api/audit";
import { ApiError } from "../../api/client";
import { type CommandLogFilter, SESSION_KINDS, type SessionKind, type TerminalSession } from "../../api/commandLog";
import { useProjects, useServers, useUsers } from "../../api/hooks";
import { nodeName } from "../../api/types";
import type { AuditTab } from "../../app/router";
import { CheckDropdown, type CheckOption } from "../filters/CheckDropdown";
import { TimeRange } from "../filters/TimeRange";
import { short } from "../ui";
import { FEmpty } from "../ui/forge";
import { KIND_LABEL, type LogPlaces, NOT_RECORDED } from "./cells";

const nf = new Intl.NumberFormat();
const list = <T,>(v: readonly T[] | undefined): readonly T[] => (Array.isArray(v) ? v : []);

export interface TabProps {
  filter: CommandLogFilter;
  places: LogPlaces;
  go: (f: CommandLogFilter, to?: AuditTab) => void;
}

const windowOf = (f: CommandLogFilter): CommandLogFilter => ({ range: f.range, since: f.since, until: f.until });
/** Whether anything but the time window limits the list. */
export const isFiltered = (f: CommandLogFilter) => !!(f.q || f.person || f.node || f.env || f.kind || f.failed || f.recording);

/** Instead of the table: the reader has no right to the log, or the server has none. */
export function refusal(e: unknown): ReactNode {
  if (!(e instanceof ApiError) || (e.status !== 403 && e.status !== 404)) return undefined;
  return (
    <div className="card">
      {e.status === 403 ? (
        <FEmpty icon={<ScrollText className="i" />} title="You can't read the command log">
          Your roles do not include reading everybody's commands (remote.history). Ask an administrator for one that does.
        </FEmpty>
      ) : (
        <FEmpty icon={<ScrollText className="i" />} title="No command log on this server">
          It needs a newer Forge server.
        </FEmpty>
      )}
    </div>
  );
}

/** Time window, person, node, environment and, unless `oneKind`, kind. People in `seen` are offered too, for readers who may not list the accounts. */
export function Filters({ filter, go, seen, oneKind, children }: { filter: CommandLogFilter; go: TabProps["go"]; seen: TerminalSession[]; oneKind?: boolean; children?: ReactNode }) {
  const users = useUsers().data;
  const nodes = useServers().data;
  const projects = useProjects().data;
  const people = new Map(seen.map((s) => [s.user_id, s.person] as const));
  for (const u of list(users)) people.set(u.id, u.display_name || u.username || u.email || short(u.id));
  const nodeOptions = new Map(seen.map((s) => [s.node.id, s.node.name] as const));
  for (const n of list(nodes)) nodeOptions.set(n.id, nodeName(n));

  const options = (m: Map<string, string>, current: string | undefined): CheckOption[] => {
    const out = [...m].filter(([id]) => id).map(([value, label]) => ({ value, label })).sort((a, b) => a.label.localeCompare(b.label));
    return current && !m.has(current) ? [...out, { value: current, label: short(current) }] : out;
  };
  const envs: CheckOption[] = list(projects).flatMap((p) => list(p.environments).map((e) => ({ value: e.id, label: `${p.name}/${e.name}`, group: p.name })));
  if (filter.env && !envs.some((e) => e.value === filter.env)) envs.push({ value: filter.env, label: short(filter.env) });
  const pick = (v: string | undefined) => (v ? [v] : []);

  return (
    <div className="flex flex-wrap items-center gap-2">
      <TimeRange presets={AUDIT_RANGES} value={filter} onChange={(r) => go({ ...filter, range: r.range, since: r.since, until: r.until })} />
      {children}
      <div className="ml-auto flex min-w-0 flex-wrap items-center justify-end gap-2">
        <CheckDropdown label="Person" placeholder="Anyone" noun="people" single options={options(people, filter.person)} value={pick(filter.person)} onChange={(v) => go({ ...filter, person: v[0] })} width="w-32" />
        <CheckDropdown label="Node" placeholder="All nodes" noun="nodes" single options={options(nodeOptions, filter.node)} value={pick(filter.node)} onChange={(v) => go({ ...filter, node: v[0] })} width="w-32" />
        <CheckDropdown label="Environment" placeholder="All environments" noun="environments" single options={envs} value={pick(filter.env)} onChange={(v) => go({ ...filter, env: v[0] })} width="w-40" />
        {!oneKind && (
          <CheckDropdown
            label="Kind"
            placeholder="Any kind"
            noun="kinds"
            single
            options={SESSION_KINDS.map((k) => ({ value: k, label: KIND_LABEL[k] }))}
            value={pick(filter.kind)}
            onChange={(v) => go({ ...filter, kind: v[0] as SessionKind | undefined })}
            width="w-32"
          />
        )}
        {isFiltered(filter) && (
          <button type="button" className="text-xs text-accent hover:underline" onClick={() => go({ ...windowOf(filter), session: filter.session, started: filter.started })}>
            Clear filters
          </button>
        )}
      </div>
    </div>
  );
}

export function NoMatch({ noun, go }: { noun: string; go: TabProps["go"] }) {
  return (
    <FEmpty icon={<SearchX className="i" />} title={`No ${noun} match`} action={<button type="button" className="btn sm" onClick={() => go({ range: "all" })}>Clear filters and show all time</button>}>
      Nothing in this window matches. Widen the time range or remove filters.
      {noun === "commands" && ` ${NOT_RECORDED}`}
    </FEmpty>
  );
}

interface Pages {
  hasNextPage: boolean;
  isFetchingNextPage: boolean;
  isFetchNextPageError: boolean;
  fetchNextPage: () => unknown;
}

export function Older({ q, loaded, noun }: { q: Pages; loaded: number; noun: string }) {
  if (!loaded) return null;
  return (
    <div className="pager">
      <span className="muted sm">{nf.format(loaded)} loaded</span>
      <span className="grow" />
      {q.isFetchNextPageError && <span className="sm t-bad">Loading older {noun} failed.</span>}
      {q.hasNextPage ? (
        <button type="button" className="btn sm" disabled={q.isFetchingNextPage} onClick={() => void q.fetchNextPage()}>
          {q.isFetchingNextPage && <Loader2 className="i animate-spin" />}
          Load older {noun}
        </button>
      ) : (
        <span className="xs faint">No older {noun}</span>
      )}
    </div>
  );
}
