// Which accounts a terminal offers on a node. Without enforced login grants:
// the saved, reported and recent ones, and any other login. With them
// (D-333): only what the grants give, or the reason there is nothing.
import type { MyNodeAccess, NodeAccess } from "../../api/loginGrants";

/** A login name the server accepts. */
export const VALID_LOGIN = /^[A-Za-z0-9_.][A-Za-z0-9_.-]{0,31}$/;

interface AccountOption {
  login: string;
  /** Where it comes from, in a word or two. */
  source: string;
}

/** Accounts known for a node, whoever may use them. */
interface KnownAccounts {
  saved: string[];
  /** Reported by the node. */
  discovered: string[];
  /** Used from this browser, the latest first. */
  recent: string[];
}

export interface AccountChoice {
  /** Only `options` work; another login would be refused. */
  limited: boolean;
  options: AccountOption[];
  /** The option to start on; `null` when there is none. */
  preselect: string | null;
  /** Why no terminal can be opened here. */
  blocked: BlockedReason | null;
}

/** `closed`: the access window is closed. `no_access`: not allowed on the node. `no_grant`: no account. `tunnel_only`: SSH tunnels only. `no_shell`: listed commands only. */
type BlockedReason = "closed" | "no_access" | "no_grant" | "tunnel_only" | "no_shell";

function blockedReason(node: MyNodeAccess["node"]): BlockedReason | null {
  if (!node) return "no_access";
  if (!node.accounts.length) return node.ssh_tunnel ? "tunnel_only" : "no_grant";
  return node.shell ? null : "no_shell";
}

/** `last` is the account used last, on any node. */
export function accountChoice(access: MyNodeAccess | undefined, known: KnownAccounts, last = ""): AccountChoice {
  // A closed window counts whether or not login grants are enforced.
  if (access?.node?.closed) return { limited: true, options: [], preselect: null, blocked: "closed" };

  if (access?.enforced) {
    const blocked = blockedReason(access.node);
    const node = access.node;
    if (blocked || !node) return { limited: true, options: [], preselect: null, blocked };

    const options = node.accounts.map((login) => {
      const word = login === node.default_account ? "default" : "granted";
      return { login, source: known.recent.includes(login) ? `${word} · recent` : word };
    });
    const usable = (l: string | null) => (l && node.accounts.includes(l) ? l : null);
    return { limited: true, options, preselect: usable(node.default_account) ?? usable(last) ?? node.accounts[0] ?? null, blocked: null };
  }

  const options: AccountOption[] = [];
  const add = (logins: string[], word: string) => {
    for (const login of logins) {
      if (options.some((o) => o.login === login)) continue;
      options.push({ login, source: word !== "recent" && known.recent.includes(login) ? `${word} · recent` : word });
    }
  };
  add(known.saved, "saved");
  add(known.discovered, "on node");
  add(known.recent, "recent");
  return { limited: false, options, preselect: options.find((o) => o.login === last)?.login ?? options[0]?.login ?? null, blocked: null };
}

/** The server's text about a closed window, as a sentence of its own. */
export function closedText(closed: string): string {
  const text = closed.replace(/`/g, '"').trim();
  return `${text.charAt(0).toUpperCase()}${text.slice(1)}${/[.!?]$/.test(text) ? "" : "."}`;
}

/**
 * Nodes whose access window is closed and that are not in `listed`: without
 * access now, the list of nodes leaves them out.
 */
export function closedElsewhere(mine: ReadonlyMap<string, NodeAccess> | undefined, listed: readonly { id: string }[]): { id: string; name: string; why: string }[] {
  return [...(mine ?? [])]
    .flatMap(([id, n]) => (n.closed && !listed.some((l) => l.id === id) ? [{ id, name: n.name, why: closedText(n.closed) }] : []))
    .sort((a, b) => a.name.localeCompare(b.name));
}

/** `at 23:00`, with the date when it is not today. */
export function endsAtText(at: number, now: number): string {
  const d = new Date(at);
  return d.toDateString() === new Date(now).toDateString() ? `at ${d.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" })}` : `on ${d.toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" })}`;
}

/** Says why there is no terminal, and what helps. `closed` is the server's text for a closed window. */
export function blockedText(reason: BlockedReason, node: string, closed = ""): string {
  switch (reason) {
    case "closed":
      return `You have no access to ${node} at this hour. ${closed && closedText(closed)}`.trim();
    case "no_access":
      return `Your roles do not include terminals on ${node}. Ask an administrator for a role that does.`;
    case "no_grant":
      return `You need a login grant for ${node}. A workspace or platform admin can add one under Team & access, Node logins.`;
    case "tunnel_only":
      return `Your login grant for ${node} is for SSH port tunnels only and names no account. A workspace or platform admin can add one under Team & access, Node logins.`;
    case "no_shell":
      return `Your login grant for ${node} allows listed commands only, so there is no shell. Run one of these with forge nodes exec:`;
  }
}
