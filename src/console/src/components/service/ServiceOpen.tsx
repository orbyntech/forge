import { ChevronDown, ExternalLink, ScrollText, SquareTerminal } from "lucide-react";
import { useState, type ReactNode } from "react";

import { useTerminals } from "../../app/terminals";
import { nodeName, type Server, type Service } from "../../api/types";
import { Pop } from "../ui/forge";
import { shortId } from "../../lib/shortId";

/** Opens a console URL in a new tab, without giving the page a handle on Forge's window. */
const openUrl = (url: string) => void window.open(url, "_blank", "noopener,noreferrer");

interface Item {
  key: string;
  label: string;
  hint?: string;
  disabled?: boolean;
  onSelect: () => void;
}

/** A `.btn` that runs its one item, or opens a menu of several (one per node). */
function OneOrMenu({ items, icon, label, title, className = "btn" }: { items: Item[]; icon: ReactNode; label: string; title: string; className?: string }) {
  const [open, setOpen] = useState(false);
  if (!items.length) return null;
  if (items.length === 1 && items[0]) {
    const it = items[0];
    return (
      <button type="button" className={className} title={it.hint ?? title} disabled={it.disabled} onClick={it.onSelect}>
        {icon}
        {label}
      </button>
    );
  }
  return (
    <Pop
      open={open}
      onOpenChange={setOpen}
      align="end"
      width={280}
      trigger={
        <button type="button" className={className} title={title} aria-haspopup="menu">
          {icon}
          {label}
          <ChevronDown className="i" />
        </button>
      }
    >
      <div className="menu" role="menu">
        {items.map((it) => (
          <button
            key={it.key}
            type="button"
            role="menuitem"
            disabled={it.disabled}
            title={it.hint}
            onClick={() => {
              setOpen(false);
              it.onSelect();
            }}
          >
            <span className="trunc">{it.label}</span>
          </button>
        ))}
      </div>
    </Pop>
  );
}

/**
 * The service header's **Open console**, then **Terminal | Logs** (both open
 * the bottom dock). The server resolves the console URLs and the shell
 * targets (only nodes the caller may open a shell on); the shell endpoints
 * still authorize and audit every session. Several nodes give a menu per node.
 */
export function ServiceOpen({ app, nodes, onLogs }: { app: Service; nodes: Server[]; onLogs: (serverId: string) => void }) {
  const terminals = useTerminals();
  const urls = Array.isArray(app.console_urls) ? app.console_urls : [];
  const shells = Array.isArray(app.shell_targets) ? app.shell_targets : [];
  const instances = Array.isArray(app.instances) ? app.instances : [];
  const nodeOf = (id: string | null | undefined) => (id ? nodes.find((n) => n.id === id) : undefined);
  const label = (id: string | null | undefined, fallback: string) => {
    const n = nodeOf(id);
    return n ? nodeName(n) : fallback;
  };

  const consoles: Item[] = urls.map((u) => ({ key: u.url, label: `${label(u.server_id, u.hostname)} · ${u.url}`, hint: u.url, onSelect: () => openUrl(u.url) }));
  const terms: Item[] = shells.map((t) => ({
    key: t.server_id,
    label: label(t.server_id, shortId(t.server_id)),
    hint: t.container ? `docker exec into ${t.container}` : "SSH terminal on the node",
    disabled: !nodeOf(t.server_id),
    onSelect: () => {
      const n = nodeOf(t.server_id);
      if (!n) return;
      if (t.container) terminals.openContainer(n, { id: t.container, name: t.container });
      else terminals.open(n);
    },
  }));
  const logs: Item[] = instances.map((i) => ({ key: i.server_id, label: `${label(i.server_id, shortId(i.server_id))}${i.role === "standby" ? " · standby" : ""}`, hint: "Tail its output in the dock", onSelect: () => onLogs(i.server_id) }));

  return (
    <>
      <OneOrMenu items={consoles} icon={<ExternalLink className="i" />} label="Open" title="Open the service's web console in a new tab" className="btn pri" />
      {(terms.length > 0 || logs.length > 0) && (
        <div className="btngroup">
          {terms.length ? (
            <OneOrMenu items={terms} icon={<SquareTerminal className="i" />} label="Terminal" title="Open a terminal (docked)" />
          ) : (
            <button type="button" className="btn" disabled title="You may not open a shell on its nodes">
              <SquareTerminal className="i" />
              Terminal
            </button>
          )}
          {logs.length ? (
            <OneOrMenu items={logs} icon={<ScrollText className="i" />} label="Logs" title="Tail logs (docked)" />
          ) : (
            <button type="button" className="btn" disabled title="Not placed on any node yet">
              <ScrollText className="i" />
              Logs
            </button>
          )}
        </div>
      )}
    </>
  );
}
