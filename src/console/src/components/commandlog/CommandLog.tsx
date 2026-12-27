// The Audit page's Commands and Terminals tabs: the command log (D-325). The
// tab and every filter live in the URL; the server filters and pages.
import { useNavigate, useSearch } from "@tanstack/react-router";
import { Loader2, ScrollText, SearchX, SquareTerminal, X } from "lucide-react";
import { type ReactNode, useMemo, useState } from "react";

import { AUDIT_RANGES } from "../../api/audit";
import { ApiError } from "../../api/client";
import { type CommandLogFilter, SESSION_KINDS, type SessionKind, type TerminalSession, parseCommandLogSearch, useCommands, useTerminalSession, useTerminalSessions } from "../../api/commandLog";
import { useProjects, useServers, useServices, useUsers } from "../../api/hooks";
import { useStacks } from "../../api/stacks";
import { nodeName } from "../../api/types";
import { useCrumbs } from "../../app/crumbs";
import type { AuditTab } from "../../app/router";
import { CheckDropdown, type CheckOption } from "../filters/CheckDropdown";
import { QueryInput } from "../filters/QueryInput";
import { TimeRange } from "../filters/TimeRange";
import { Switch, short, time } from "../ui";
import { DataTable } from "../ui/datatable";
import { FEmpty, PageHead } from "../ui/forge";
import { KIND_LABEL, type LogPlaces, NOT_RECORDED, OpenFor, Where, commandColumns, terminalColumns } from "./cells";

const nf = new Intl.NumberFormat();
const list = <T,>(v: readonly T[] | undefined): readonly T[] => (Array.isArray(v) ? v : []);

function useLogPlaces(): LogPlaces {
  const projects = useProjects().data;
  const services = useServices().data;
  const stacks = useStacks().data;
  return useMemo(
    () => ({
      projects: new Map(list(projects).flatMap((p) => list(p.environments).map((e) => [e.id, p.id] as const))),
      services: new Set(list(services).map((s) => s.id)),
      stacks: new Set(list(stacks).map((s) => s.stack.id)),
    }),
    [projects, services, stacks],
  );
}

/** `tabs` is the page's tab bar, shown under the heading. */
export default function CommandLog({ tab, tabs }: { tab: AuditTab; tabs: ReactNode }) {
  useCrumbs([{ label: "Audit log", to: "/audit" }, { label: tab === "commands" ? "Commands" : "Terminals" }]);
  const search = useSearch({ from: "/audit" });
  const navigate = useNavigate();
  const filter = useMemo(() => parseCommandLogSearch(search), [search]);
  const go = (f: CommandLogFilter, to: AuditTab = tab) =>
    void navigate({
      to: "/audit",
      search: { ...f, tab: to, q: f.q?.trim() || undefined, started: f.started || undefined, since: f.range ? undefined : f.since, until: f.range ? undefined : f.until },
      replace: to === tab,
    });
  const places = useLogPlaces();

  return (
    <>
      <PageHead
        title="Audit log"
        sub={tab === "commands" ? "Commands run in terminals opened through Forge, newest first." : "Terminals opened through Forge, newest first. Select one to see its commands."}
        info={`${NOT_RECORDED} Secrets are masked on the node before a command is sent.`}
      />
      {tabs}
      <div className="mt">{tab === "commands" ? <Commands filter={filter} places={places} go={go} /> : <Terminals filter={filter} places={places} go={go} />}</div>
    </>
  );
}

interface TabProps {
  filter: CommandLogFilter;
  places: LogPlaces;
  go: (f: CommandLogFilter, to?: AuditTab) => void;
}

const windowOf = (f: CommandLogFilter): CommandLogFilter => ({ range: f.range, since: f.since, until: f.until });
const isFiltered = (f: CommandLogFilter) => !!(f.q || f.person || f.node || f.env || f.kind);

function Commands({ filter, places, go }: TabProps) {
  const [live, setLive] = useState(false);
  const q = useCommands(filter, live);
  const session = useTerminalSession(filter.session);
  const columns = useMemo(() => commandColumns(places), [places]);
  const rows = q.data?.pages.flatMap((p) => p.items) ?? [];
  const blocked = refusal(q.error);

  return (
    <>
      <div className="mb-3 space-y-2">
        <QueryInput
          key={filter.q ?? ""}
          value={filter.q ?? ""}
          onRun={(text) => {
            setLive(false);
            if (text.trim() !== (filter.q?.trim() ?? "")) go({ ...filter, q: text });
            else void q.refetch();
          }}
          loading={q.isFetching}
          live={live}
          liveDisabled={q.isSuccess ? undefined : "Waiting for the first page"}
          onLive={setLive}
          label="Search commands"
          placeholder="Text in the command  (Enter to run)"
          noun="commands"
          liveEvery="5 seconds"
        />
        <Filters filter={filter} go={go} seen={rows.map((r) => r.session)}>
          <Switch checked={!!filter.started} onChange={(started) => go({ ...filter, started })} label={<span className="text-xs">Include commands started by scripts</span>} title="Off: only commands somebody typed" />
        </Filters>
      </div>
      {filter.session && <OneTerminal id={filter.session} s={session.data} loading={session.isPending} places={places} onClose={() => go({ ...filter, session: undefined, range: "24h" })} />}
      {blocked ?? (
        <>
          <DataTable
            rows={rows}
            rowKey={(c) => c.id}
            columns={columns}
            noun="commands"
            storageKey="command-log"
            pageSize={25}
            dense
            loading={q.isPending}
            error={q.error}
            empty={<NoCommands filter={filter} session={session.data} go={go} />}
          />
          <Older q={q} loaded={rows.length} noun="commands" />
        </>
      )}
    </>
  );
}

function Terminals({ filter, places, go }: TabProps) {
  const q = useTerminalSessions(filter);
  const columns = useMemo(() => terminalColumns(places), [places]);
  const rows = q.data?.pages.flatMap((p) => p.items) ?? [];
  const blocked = refusal(q.error);

  return (
    <>
      <div className="mb-3">
        <Filters filter={filter} go={go} seen={rows} />
      </div>
      {blocked ?? (
        <>
          <DataTable
            rows={rows}
            rowKey={(s) => s.id}
            columns={columns}
            noun="terminals"
            storageKey="terminal-log"
            pageSize={25}
            dense
            loading={q.isPending}
            error={q.error}
            onRow={(s) => go({ session: s.id, range: "all" }, "commands")}
            empty={
              isFiltered(filter) || filter.range !== "all" ? (
                <NoMatch noun="terminals" go={go} />
              ) : (
                <FEmpty icon={<SquareTerminal className="i" />} title="No terminals yet">
                  Every terminal opened through Forge, in the console or with the CLI, is listed here.
                </FEmpty>
              )
            }
          />
          <Older q={q} loaded={rows.length} noun="terminals" />
        </>
      )}
    </>
  );
}

/** Instead of the table: the reader has no right to the log, or the server has none. */
function refusal(e: unknown): ReactNode {
  if (!(e instanceof ApiError) || (e.status !== 403 && e.status !== 404)) return undefined;
  return (
    <div className="card">
      {e.status === 403 ? (
        <FEmpty icon={<ScrollText className="i" />} title="You can't read the command log">
          The auditor or an admin role is required.
        </FEmpty>
      ) : (
        <FEmpty icon={<ScrollText className="i" />} title="No command log on this server">
          It needs a newer Forge server.
        </FEmpty>
      )}
    </div>
  );
}

/** Time window, person, node, environment and kind. People in `seen` are offered too, for readers who may not list the accounts. */
function Filters({ filter, go, seen, children }: { filter: CommandLogFilter; go: TabProps["go"]; seen: TerminalSession[]; children?: ReactNode }) {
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
        {isFiltered(filter) && (
          <button type="button" className="text-xs text-accent hover:underline" onClick={() => go({ ...windowOf(filter), session: filter.session, started: filter.started })}>
            Clear filters
          </button>
        )}
      </div>
    </div>
  );
}

/** Which terminal the list is limited to. */
function OneTerminal({ id, s, loading, places, onClose }: { id: string; s: TerminalSession | null | undefined; loading: boolean; places: LogPlaces; onClose: () => void }) {
  return (
    <div className="mb-3 flex min-w-0 flex-wrap items-center gap-x-3 gap-y-1 rounded-lg border border-line px-3 py-1.5 text-xs">
      <SquareTerminal aria-hidden className="size-3.5 shrink-0 text-accent" />
      {s ? (
        <>
          <span className="min-w-0 truncate">
            {KIND_LABEL[s.kind]} of <b>{s.person || "—"}</b>
            {s.login && <span className="font-mono text-2xs text-muted"> ({s.login})</span>}
          </span>
          <Where s={s} places={places} />
          <span className="text-muted">{time(s.started_at)}</span>
          <OpenFor s={s} />
          {!s.recorded && <span className="text-warn">Its commands are not recorded.</span>}
        </>
      ) : (
        <span className="text-muted">
          Only the terminal <span className="font-mono text-2xs">{short(id)}</span>
          {!loading && " (its details could not be loaded)"}
        </span>
      )}
      <button type="button" className="ml-auto inline-flex items-center gap-1 text-accent hover:underline" onClick={onClose}>
        <X aria-hidden className="size-3.5" /> All terminals
      </button>
    </div>
  );
}

function NoMatch({ noun, go }: { noun: string; go: TabProps["go"] }) {
  return (
    <FEmpty icon={<SearchX className="i" />} title={`No ${noun} match`} action={<button type="button" className="btn sm" onClick={() => go({ range: "all" })}>Clear filters and show all time</button>}>
      Nothing in this window matches. Widen the time range or remove filters.
      {noun === "commands" && ` ${NOT_RECORDED}`}
    </FEmpty>
  );
}

function NoCommands({ filter, session, go }: { filter: CommandLogFilter; session: TerminalSession | null | undefined; go: TabProps["go"] }) {
  if (filter.session && session && !session.recorded)
    return (
      <FEmpty icon={<SquareTerminal className="i" />} title="This terminal's commands are not recorded">
        {NOT_RECORDED}
      </FEmpty>
    );
  if (filter.session && !isFiltered(filter) && filter.range === "all")
    return (
      <FEmpty icon={<SquareTerminal className="i" />} title="No commands in this terminal">
        Nothing was typed in it{session && !session.ended_at ? " yet" : ""}.
      </FEmpty>
    );
  if (isFiltered(filter) || filter.range !== "all") return <NoMatch noun="commands" go={go} />;
  return (
    <FEmpty icon={<SquareTerminal className="i" />} title="No commands yet">
      Commands typed in a terminal opened through Forge appear here. {NOT_RECORDED}
    </FEmpty>
  );
}

interface Pages {
  hasNextPage: boolean;
  isFetchingNextPage: boolean;
  isFetchNextPageError: boolean;
  fetchNextPage: () => unknown;
}

function Older({ q, loaded, noun }: { q: Pages; loaded: number; noun: string }) {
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
