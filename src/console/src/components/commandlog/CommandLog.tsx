// The Audit page's Commands, Sent commands and Terminals tabs: the command log
// (D-325). The tab and every filter live in the URL; the server filters and pages.
import { Link, useNavigate, useSearch } from "@tanstack/react-router";
import { SquareTerminal, X } from "lucide-react";
import { type ComponentType, type ReactNode, useMemo, useState } from "react";

import { type CommandLogFilter, type TerminalSession, parseCommandLogSearch, useCommands, useTerminalSession, useTerminalSessions } from "../../api/commandLog";
import { useProjects, useServices } from "../../api/hooks";
import { useStacks } from "../../api/stacks";
import { useCrumbs } from "../../app/crumbs";
import type { AuditTab } from "../../app/router";
import { QueryInput } from "../filters/QueryInput";
import { NotComplete, RecordingSize, WatchButton, useWatch } from "../recordings/Watch";
import { Switch, short, time } from "../ui";
import { DataTable } from "../ui/datatable";
import { FEmpty, PageHead } from "../ui/forge";
import { KIND_LABEL, type LogPlaces, NOT_RECORDED, OpenFor, Where, commandColumns, terminalColumns } from "./cells";
import { Filters, NoMatch, Older, type TabProps, isFiltered, refusal } from "./LogParts";
import { SentCommands } from "./SentCommands";
import { SentDrawer } from "./SentDrawer";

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

const TABS: Record<AuditTab, { label: string; sub: string; info: string; Body: ComponentType<TabProps> }> = {
  commands: {
    label: "Commands",
    sub: "Commands run in terminals opened through Forge, newest first.",
    info: `${NOT_RECORDED} Secrets are masked on the node before a command is sent.`,
    Body: Commands,
  },
  sent: {
    label: "Sent commands",
    sub: "Single commands sent to a node with forge nodes exec, newest first. Select one for the details.",
    info: "Each command is kept as it was sent, with secrets masked, on every kind of node. An exit status that did not come back is shown as not known: the command may have done its work.",
    Body: SentCommands,
  },
  terminals: {
    label: "Terminals",
    sub: "Terminals opened through Forge, newest first. Select one to see its commands.",
    info: `${NOT_RECORDED} Secrets are masked on the node before a command is sent.`,
    Body: Terminals,
  },
};

/** `tabs` is the page's tab bar, shown under the heading. */
export default function CommandLog({ tab, tabs }: { tab: AuditTab; tabs: ReactNode }) {
  const { label, sub, info, Body } = TABS[tab];
  useCrumbs([{ label: "Audit log", to: "/audit" }, { label }]);
  const search = useSearch({ from: "/audit" });
  const navigate = useNavigate();
  const filter = useMemo(() => parseCommandLogSearch(search), [search]);
  const go = (f: CommandLogFilter, to: AuditTab = tab) =>
    void navigate({
      to: "/audit",
      search: { ...f, tab: to, q: f.q?.trim() || undefined, started: f.started || undefined, failed: f.failed || undefined, recording: f.recording || undefined, since: f.range ? undefined : f.since, until: f.range ? undefined : f.until },
      replace: to === tab,
    });
  const places = useLogPlaces();

  return (
    <>
      <PageHead title="Audit log" sub={sub} info={info} />
      {tabs}
      <div className="mt">
        <Body filter={filter} places={places} go={go} />
      </div>
    </>
  );
}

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
  // A command sent through a node's Docker API; a shell opens its commands instead.
  const [open, setOpen] = useState<TerminalSession | null>(null);
  const watch = useWatch();
  const columns = terminalColumns(places, watch);
  const rows = q.data?.pages.flatMap((p) => p.items) ?? [];
  const blocked = refusal(q.error);

  return (
    <>
      <div className="mb-3">
        <Filters filter={filter} go={go} seen={rows}>
          <Switch checked={!!filter.recording} onChange={(recording) => go({ ...filter, recording })} label={<span className="text-xs">Only with a recording</span>} title="Terminals whose recording can be watched" />
        </Filters>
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
            onRow={(s) => (s.sent ? setOpen(s) : go({ session: s.id, range: "all" }, "commands"))}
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
      {open && <SentDrawer s={open} places={places} onClose={() => setOpen(null)} />}
      {watch.dialog}
    </>
  );
}

/** Which terminal the list is limited to. */
function OneTerminal({ id, s, loading, places, onClose }: { id: string; s: TerminalSession | null | undefined; loading: boolean; places: LogPlaces; onClose: () => void }) {
  const watch = useWatch();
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
          {s.approval && (
            <Link to="/approvals" search={{ tab: "nodes", id: s.approval }} className="text-accent hover:underline">
              Approved request
            </Link>
          )}
          {!s.recorded && <span className="text-warn">Its commands are not recorded.</span>}
          {s.recording && (
            <span className="inline-flex items-center gap-2">
              <span className="text-muted">{s.sent && !s.sent.tty ? "Output" : "Recording"}</span>
              <RecordingSize s={s} />
              <NotComplete s={s} />
              <WatchButton s={s} watch={watch} />
            </span>
          )}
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
      {watch.dialog}
    </div>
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
