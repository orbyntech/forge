/**
 * Asks which account to open a terminal as: the node's saved accounts, the
 * accounts the node reports ("on node"), the ones you used recently on it,
 * or another login. Searchable; Enter picks
 * the highlighted entry. "Save for this node" adds a typed login to the
 * node's list (needs server.manage; the server checks).
 * Where login grants are enforced (D-333), only the granted accounts.
 */
import { useQueryClient } from "@tanstack/react-query";
import { Search, SquareTerminal, UserRound } from "lucide-react";
import { useEffect, useMemo, useState } from "react";

import { saveServerLogins, serverLoginsKey, useServerLogins } from "../../api/hooks";
import { useMyNodeAccess } from "../../api/loginGrants";
import { errorText, useToast } from "../../app/toast";
import { Button, Modal } from "../ui";
import { readJsonPref, writeJsonPref } from "../../app/prefs";
import { VALID_LOGIN, accountChoice } from "./accountChoice";
import { AccessEnds, LoginBlocked } from "./LoginBlocked";

export interface PickNode {
  id: string;
  hostname: string;
  display_name?: string | null;
}

const RECENT_KEY = (id: string) => `forge-term-recent:${id}`;

export function recentLogins(nodeId: string): string[] {
  const v = readJsonPref<unknown>(RECENT_KEY(nodeId), []);
  return Array.isArray(v) ? v.filter((x): x is string => typeof x === "string").slice(0, 8) : [];
}

export function rememberLogin(nodeId: string, login: string) {
  writeJsonPref(RECENT_KEY(nodeId), [login, ...recentLogins(nodeId).filter((l) => l !== login)].slice(0, 8));
}

export function LoginPicker({ node, onPick, onClose }: { node: PickNode | null; onPick: (login: string) => void; onClose: () => void }) {
  const qc = useQueryClient();
  const toast = useToast();
  const logins = useServerLogins(node?.id).data;
  const saved = logins ? (logins.saved ?? logins.logins) : undefined;
  const discovered = logins?.discovered;
  const [q, setQ] = useState("");
  // The highlighted row; `null` until somebody moves it.
  const [moved, setActive] = useState<number | null>(null);
  const [save, setSave] = useState(false);

  useEffect(() => {
    setQ("");
    setActive(null);
    setSave(false);
  }, [node?.id]);

  const access = useMyNodeAccess(node?.id);
  const checking = !!node && access.isPending;
  const choice = useMemo(
    () => accountChoice(access.data, { saved: saved ?? [], discovered: discovered ?? [], recent: node ? recentLogins(node.id) : [] }),
    [access.data, node, saved, discovered],
  );
  const typed = q.trim();
  const needle = typed.toLowerCase();
  const options = checking ? [] : needle ? choice.options.filter((o) => o.login.toLowerCase().includes(needle)) : choice.options;
  const typedIsNew = !checking && !choice.limited && typed !== "" && !options.some((o) => o.login === typed);
  const typedValid = VALID_LOGIN.test(typed);
  // Granted accounts start on their default; the others on the first row.
  const active = moved ?? (choice.limited ? Math.max(0, options.findIndex((o) => o.login === choice.preselect)) : 0);

  const choose = async (login: string, persist: boolean) => {
    if (!node) return;
    if (persist && !(saved ?? []).includes(login)) {
      try {
        await saveServerLogins(node.id, [...(saved ?? []), login]);
        void qc.invalidateQueries({ queryKey: serverLoginsKey(node.id) });
      } catch (e) {
        toast(`Not saved for this node: ${errorText(e)}`, "error");
      }
    }
    rememberLogin(node.id, login);
    onPick(login);
  };

  const total = options.length + (typedIsNew ? 1 : 0);
  const name = node ? node.display_name || node.hostname : "";

  if (node && choice.blocked)
    return (
      <Modal open onOpenChange={(o) => !o && onClose()} title="Open terminal" description={name}>
        <div className="space-y-3">
          <LoginBlocked reason={choice.blocked} nodeId={node.id} node={name} access={access.data?.node} onLeave={onClose} />
          <div className="flex justify-end">
            <Button onClick={onClose}>Close</Button>
          </div>
        </div>
      </Modal>
    );

  return (
    <Modal open={!!node} onOpenChange={(o) => !o && onClose()} title="Open terminal" description={node ? `Choose the account on ${name}.` : undefined}>
      <div className="space-y-3">
        <div className="flex items-center gap-1.5 rounded-md border border-line px-2.5 focus-within:border-accent">
          <Search className="size-3.5 text-faint" />
          <input
            autoFocus
            value={q}
            onChange={(e) => (setQ(e.target.value), setActive(null))}
            onKeyDown={(e) => {
              if (e.key === "ArrowDown") { e.preventDefault(); setActive(Math.min(active + 1, Math.max(total - 1, 0))); }
              else if (e.key === "ArrowUp") { e.preventDefault(); setActive(Math.max(active - 1, 0)); }
              else if (e.key === "Enter") {
                e.preventDefault();
                if (active < options.length) void choose(options[active]!.login, false);
                else if (typedIsNew && typedValid) void choose(typed, save);
              }
            }}
            placeholder={choice.limited ? "Search your accounts" : "Search or type an account, e.g. deploy"}
            aria-label="Account"
            data-bare className="h-9 w-full bg-transparent text-sm-dense outline-none placeholder:text-faint"
          />
        </div>
        <div className="max-h-64 min-h-24 overflow-y-auto rounded-md border border-line py-1" role="listbox">
          {options.map((o, i) => (
            <button
              key={o.login}
              type="button"
              role="option"
              aria-selected={i === active}
              onMouseEnter={() => setActive(i)}
              onClick={() => void choose(o.login, false)}
              className={`flex w-full items-center gap-2 px-3 py-1.5 text-left text-sm-dense ${i === active ? "bg-accent-soft" : ""}`}
            >
              <UserRound className="size-3.5 text-muted" />
              <span className="flex-1 font-mono">{o.login}</span>
              <span className="text-2xs text-faint">{o.source}</span>
            </button>
          ))}
          {typedIsNew && (
            <button
              type="button"
              disabled={!typedValid}
              onMouseEnter={() => setActive(options.length)}
              onClick={() => void choose(typed, save)}
              className={`flex w-full items-center gap-2 px-3 py-1.5 text-left text-sm-dense disabled:opacity-50 ${active === options.length ? "bg-accent-soft" : ""}`}
            >
              <SquareTerminal className="size-3.5 text-muted" />
              <span className="flex-1">
                Connect as <span className="font-mono">{typed}</span>
              </span>
              {!typedValid && <span className="text-2xs text-bad">invalid name</span>}
            </button>
          )}
          {!total && (
            <p className="px-3 py-1.5 text-sm-dense text-muted">
              {checking ? "Checking which accounts you may use…" : choice.limited ? "None of your accounts matches." : "No saved accounts yet. Type the login you want to use."}
            </p>
          )}
        </div>
        {choice.limited && <p className="text-xs text-faint">These are the accounts your login grants give you on this node.</p>}
        <AccessEnds at={access.data?.node?.ends_at} />
        {access.isError && <p className="text-xs text-warn">Could not check your login grants: {errorText(access.error)}. The server still checks the account.</p>}
        {typedIsNew && typedValid && (
          <label className="flex items-center gap-2 text-xs text-muted">
            <input type="checkbox" checked={save} onChange={(e) => setSave(e.target.checked)} /> Save <span className="font-mono">{typed}</span> for this node (admins)
          </label>
        )}
        <div className="flex justify-end">
          <Button onClick={onClose}>Cancel</Button>
        </div>
      </div>
    </Modal>
  );
}
