// What the lists and details of requests and of break-glass share.
import { Link } from "@tanstack/react-router";
import { Clock, Container, ShieldAlert, SquareChevronRight, SquareTerminal } from "lucide-react";
import type { ReactNode } from "react";

import type { Named } from "../../api/loginGrants";
import { CopyIcon } from "../ui";
import { Pill, StatusBadge } from "../ui/forge";
import { statusWord } from "./requests";

const nf = new Intl.NumberFormat();

/** A link to one request. In a pop-out terminal it opens a new tab, so that the terminal stays. */
export function RequestLink({ id, children = "Open the request", onClick, className = "" }: { id: string; children?: ReactNode; onClick?: () => void; className?: string }) {
  const away = window.location.pathname.startsWith("/popout/");
  return (
    <Link to="/approvals" search={{ tab: "nodes", id }} target={away ? "_blank" : undefined} onClick={onClick} className={`text-xs font-medium text-accent hover:underline ${className}`}>
      {children}
    </Link>
  );
}

const ICONS: Record<string, typeof Clock> = { shell: SquareTerminal, container: Container, extension: Clock };

export function KindIcon({ kind }: { kind: string }) {
  const Icon = ICONS[kind] ?? SquareChevronRight;
  return <Icon aria-hidden className="size-3.5 shrink-0 text-muted" />;
}

export function RequestStatus({ status }: { status: string }) {
  const { label, tone } = statusWord(status);
  return <StatusBadge status={status} tone={tone} label={label} />;
}

export function NodeLink({ node }: { node: Named | null }) {
  if (!node?.id) return <span className="faint">{node?.name ?? "—"}</span>;
  return (
    <Link to="/nodes/$nodeId" params={{ nodeId: node.id }} className="block min-w-0 truncate font-medium hover:text-accent" title={node.name} onClick={(e) => e.stopPropagation()}>
      {node.name}
    </Link>
  );
}

export const Protected = () => (
  <Pill tone="bad" title="An environment on this node is protected" className="shrink-0">
    <ShieldAlert className="i" /> protected
  </Pill>
);

/**
 * A command somebody else typed, in full and in the order of its characters:
 * text that is written from right to left must not change how it reads.
 */
export function WholeCommand({ text }: { text: string }) {
  const lines = [...text].length;
  return (
    <section aria-label="Command">
      <div className="mb-1 flex min-w-0 items-center gap-2 text-xs">
        <span className="font-medium">The whole command</span>
        <span className="min-w-0 truncate text-faint">
          {nf.format(lines)} {lines === 1 ? "character" : "characters"}, secrets are masked
        </span>
        <CopyIcon text={text} label="Copy command" className="-my-1 ml-auto" />
      </div>
      <pre dir="ltr" className="rounded-md border border-line bg-panel-2 px-2.5 py-2 font-mono text-xs [overflow-wrap:anywhere] whitespace-pre-wrap select-text [unicode-bidi:bidi-override]">
        {text || "—"}
      </pre>
    </section>
  );
}

/** One line of the command for a list. It is cut there, and only the details can be approved. */
export function CommandLine({ text }: { text: string }) {
  return (
    <code dir="ltr" className="block min-w-0 truncate font-mono text-2xs text-muted [unicode-bidi:bidi-override]">
      {text}
    </code>
  );
}
