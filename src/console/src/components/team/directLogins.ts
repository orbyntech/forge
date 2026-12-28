// Accounts that can log in without Forge (D-338), in words.
import type { DirectAccount, DirectNode } from "../../api/directLogins";

export type DirectState = "open" | "unknown" | "none";

/** `unknown` is not `none`: the node did not say. */
export const directState = (n: DirectNode): DirectState => (n.accounts === null ? "unknown" : n.accounts.length ? "open" : "none");

export const DIRECT: Record<DirectState, { label: string; why: string }> = {
  open: { label: "Can log in", why: "These accounts can log in over SSH without Forge." },
  unknown: { label: "Not known", why: "The node does not say: it is not a Linux node, or its agent is older. It may well have such accounts." },
  none: { label: "None found", why: "The node found no account with a key or a password for SSH. It does not look at Match blocks or AuthorizedKeysCommand of its sshd." },
};

/** `2 keys, password`: how the account can log in. */
export function waysText(a: DirectAccount): string {
  const ways = [a.keys ? `${a.keys} ${a.keys === 1 ? "key" : "keys"}` : "", a.password ? "password" : ""].filter(Boolean);
  return ways.join(", ") || "how is not known";
}
