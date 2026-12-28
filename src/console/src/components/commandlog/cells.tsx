// The columns of the command log's two tables. Names come with each row (the
// ones things had then); links need only their ids.
import { Link } from "@tanstack/react-router";
import { ChevronDown, ChevronRight } from "lucide-react";
import { useState } from "react";

import type { CommandRow, NamedRef, SessionKind, TerminalSession } from "../../api/commandLog";
import { CopyIcon, ago, stamp, time } from "../ui";
import type { Column } from "../ui/datatable";
import { Pill } from "../ui/forge";
import { uptime } from "../../lib/format";
import { NotComplete, RecordingSize, type Watch, WatchButton } from "../recordings/Watch";
import { outcomeReason } from "./outcome";

const nf = new Intl.NumberFormat();
const LINK = "text-accent hover:underline";

export const KIND_LABEL: Record<SessionKind, string> = { terminal: "Node shell", container: "Container shell", exec: "Single command" };
const CLIENT_LABEL: Record<string, string> = { console: "Console", cli: "CLI", docker: "Docker API" };
/** What somebody used to open it. */
export const clientLabel = (client: string) => (CLIENT_LABEL[client] ?? client) || "—";

/** What the rows' ids belong to, for links; a missing entry shows the name only. */
export interface LogPlaces {
  /** Environment id to its project's id. */
  projects: Map<string, string>;
  services: Set<string>;
  stacks: Set<string>;
}

export const Dash = () => <span className="faint">—</span>;

export const When = ({ at }: { at: number }) => (
  <time className="mono xs faint" title={`${time(at)} · ${ago(at)}`} dateTime={new Date(at).toISOString()}>
    {stamp(at)}
  </time>
);

function ServiceName({ service, places }: { service: NamedRef; places: LogPlaces }) {
  if (places.services.has(service.id)) return <Link to="/services/$serviceId" params={{ serviceId: service.id }} className={LINK}>{service.name}</Link>;
  if (places.stacks.has(service.id)) return <Link to="/stacks/$stackId" params={{ stackId: service.id }} className={LINK}>{service.name}</Link>;
  return <span>{service.name}</span>;
}

/** `web-1 → lab-a`, and under it the service the container belongs to. */
export function Where({ s, places }: { s: TerminalSession; places: LogPlaces }) {
  return (
    <span className="block max-w-52 min-w-0 text-xs" title={`${s.container ? `${s.container} on ` : ""}${s.node.name}${s.service ? ` (${s.service.name})` : ""}`}>
      <span className="flex min-w-0 items-center gap-1">
        {s.container && (
          <>
            {s.node.id ? (
              <Link to="/nodes/$nodeId/containers/$containerId" params={{ nodeId: s.node.id, containerId: s.container }} className={`min-w-0 truncate ${LINK}`}>
                {s.container}
              </Link>
            ) : (
              <span className="min-w-0 truncate">{s.container}</span>
            )}
            <span aria-label="on" className="shrink-0 text-faint">→</span>
          </>
        )}
        {s.node.id ? (
          <Link to="/nodes/$nodeId" params={{ nodeId: s.node.id }} className={`truncate ${s.container ? "max-w-24 shrink-0" : "min-w-0"} ${LINK}`}>
            {s.node.name}
          </Link>
        ) : (
          <Dash />
        )}
      </span>
      {s.service && (
        <span className="block truncate text-2xs text-faint">
          of <ServiceName service={s.service} places={places} />
        </span>
      )}
    </span>
  );
}

export function Environments({ list, places }: { list: NamedRef[]; places: LogPlaces }) {
  const first = list[0];
  if (!first) return <Dash />;
  const project = places.projects.get(first.id);
  return (
    <span className="inline-flex max-w-32 min-w-0 items-center gap-1 text-xs" title={list.map((e) => e.name).join(", ")}>
      {project ? (
        <Link to="/projects/$projectId/env/$envId" params={{ projectId: project, envId: first.id }} className={`min-w-0 truncate ${LINK}`}>
          {first.name}
        </Link>
      ) : (
        <span className="min-w-0 truncate">{first.name}</span>
      )}
      {list.length > 1 && <span className="shrink-0 text-faint">+{list.length - 1}</span>}
    </span>
  );
}

export const Person = ({ s }: { s: TerminalSession }) => (
  <b className="trunc" style={{ display: "inline-block", maxWidth: 130, verticalAlign: "bottom" }} title={s.person}>
    {s.person || "—"}
  </b>
);

/** Commands longer than this, or with line breaks, can be opened in full. */
const LONG = 72;

/** The command in monospace, with copy, and what is known to be missing. */
function CommandText({ c }: { c: CommandRow }) {
  const [open, setOpen] = useState(false);
  const long = c.command.length > LONG || c.command.includes("\n");
  const Chevron = open ? ChevronDown : ChevronRight;
  return (
    <span className="block w-[clamp(16rem,25vw,48rem)] min-w-0">
      <span className={`flex min-w-0 gap-1 ${open ? "items-start" : "items-center"}`}>
        {long && (
          <button
            type="button"
            aria-expanded={open}
            aria-label={open ? "Show less of the command" : "Show the whole command"}
            className="grid size-5 shrink-0 place-items-center rounded text-faint hover:bg-panel-2 hover:text-fg focus-visible:outline-2 focus-visible:outline-accent"
            onClick={() => setOpen(!open)}
          >
            <Chevron aria-hidden className="size-3.5" />
          </button>
        )}
        <code className={`min-w-0 font-mono text-xs select-text ${open ? "[overflow-wrap:anywhere] whitespace-pre-wrap" : "truncate"}`} title={open ? undefined : c.command}>
          {c.command || "—"}
        </code>
        {c.truncated && (
          <Pill tone="warn" title="The command was longer than Forge keeps; the rest was not recorded">
            cut short
          </Pill>
        )}
        {!c.typed && (
          <Pill tone="line" title="Another command, such as a script, started it">
            by a script
          </Pill>
        )}
        {c.command && <CopyIcon text={c.command} label="Copy command" className="-my-1" />}
      </span>
      {c.skipped > 0 && (
        <span className="block text-2xs whitespace-normal text-warn">
          {nf.format(c.skipped)} {c.skipped === 1 ? "command was" : "commands were"} left out {c.command ? "before this one" : "at the end"}
        </span>
      )}
    </span>
  );
}

export function commandColumns(places: LogPlaces): Column<CommandRow>[] {
  return [
    { id: "when", header: "When", sort: (c) => -c.at, cell: (c) => <When at={c.at} /> },
    { id: "person", header: "Person", sort: (c) => c.session.person, cell: (c) => <Person s={c.session} /> },
    { id: "where", header: "Where", sort: (c) => `${c.session.node.name} ${c.session.container ?? ""}`, cell: (c) => <Where s={c.session} places={places} /> },
    { id: "env", header: "Environment", cell: (c) => <Environments list={c.session.environments} places={places} /> },
    {
      id: "dir",
      header: "Directory",
      sort: (c) => c.directory,
      cell: (c) => (
        <span className="mono xs muted trunc" style={{ display: "block", maxWidth: 130 }} title={c.directory}>
          {c.directory || "—"}
        </span>
      ),
    },
    { id: "command", header: "Command", cell: (c) => <CommandText c={c} /> },
    { id: "account", header: "Ran as", sort: (c) => c.account, cell: (c) => <span className="mono xs">{c.account || "—"}</span> },
  ];
}

const seconds = (ms: number) => (ms < 60_000 ? `${Math.max(0, Math.floor(ms / 1000))}s` : uptime(Math.floor(ms / 1000)));

/** How long a terminal was open, or that it still is. */
export function OpenFor({ s, now = Date.now() }: { s: TerminalSession; now?: number }) {
  if (!s.started_at) return <Dash />;
  if (s.ended_at)
    return (
      <span className="mono xs" title={`Ended ${time(s.ended_at)}${s.outcome ? `. ${outcomeReason(s.outcome.reason)}` : ""}`}>
        {seconds(s.ended_at - s.started_at)}
      </span>
    );
  return (
    <Pill tone="ok" title={`Open since ${time(s.started_at)}`}>
      open · {seconds(now - s.started_at)}
    </Pill>
  );
}

export const NOT_RECORDED = "Commands are recorded on Linux nodes with a current agent, not on Windows, and not in container shells opened over SSH.";

/** The kind and, for a command sent to a container, the command. */
function Kind({ s }: { s: TerminalSession }) {
  if (!s.sent) return <span className="sm">{KIND_LABEL[s.kind]}</span>;
  return (
    <span className="block max-w-28 min-w-0">
      <span className="sm block">{s.kind === "container" ? "Container command" : KIND_LABEL[s.kind]}</span>
      <code className="block truncate font-mono text-2xs text-faint" title={s.sent.text}>
        {s.sent.text || "—"}
      </code>
    </span>
  );
}

export function terminalColumns(places: LogPlaces, watch: Watch): Column<TerminalSession>[] {
  return [
    { id: "started", header: "Started", sort: (s) => -s.started_at, cell: (s) => <When at={s.started_at} /> },
    { id: "person", header: "Person", sort: (s) => s.person, cell: (s) => <Person s={s} /> },
    { id: "kind", header: "Kind", sort: (s) => s.kind, cell: (s) => <Kind s={s} /> },
    { id: "where", header: "Where", sort: (s) => `${s.node.name} ${s.container ?? ""}`, cell: (s) => <Where s={s} places={places} /> },
    { id: "env", header: "Environment", hidden: true, cell: (s) => <Environments list={s.environments} places={places} /> },
    {
      id: "login",
      header: "Login",
      sort: (s) => s.login,
      cell: (s) => (
        <span className="block">
          <span className="mono xs block">{s.login || "—"}</span>
          <span className="block text-2xs whitespace-nowrap text-faint" title="What it was opened with">
            {clientLabel(s.client)}
          </span>
        </span>
      ),
    },
    { id: "open", header: "Open for", sort: (s) => (s.ended_at ?? Date.now()) - s.started_at, cell: (s) => <OpenFor s={s} /> },
    {
      id: "recorded",
      header: "Commands",
      sort: (s) => (s.recorded ? 0 : 1),
      cell: (s) => (s.recorded ? <Pill tone="ok">recorded</Pill> : <Pill tone="line" title={NOT_RECORDED}>not recorded</Pill>),
    },
    {
      id: "recording",
      header: "Recording",
      sort: (s) => (s.recording ? -s.recording.bytes : 1),
      cell: (s) => (
        <span className="flex w-28 flex-wrap items-center gap-x-2 whitespace-nowrap">
          <RecordingSize s={s} />
          <WatchButton s={s} watch={watch} />
          <NotComplete s={s} />
        </span>
      ),
    },
  ];
}
