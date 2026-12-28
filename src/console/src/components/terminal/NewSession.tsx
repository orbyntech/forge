// The dialog that opens a shell on a node or in a container.
import { Container, Server, SquareTerminal } from "lucide-react";
import { useState } from "react";

import { type ContainerSummary, useContainerQuery, useMe, useServerLogins, useServers } from "../../api/hooks";
import { useMyNodeAccess, useMyNodes } from "../../api/loginGrants";
import { useTerminals } from "../../app/terminals";
import { errorText } from "../../app/toast";
import { Button, Field, Input, Modal, Select } from "../ui";
import { accountChoice, closedElsewhere, VALID_LOGIN } from "./accountChoice";
import { AccessEnds, LoginBlocked } from "./LoginBlocked";
import { recentLogins } from "./recentLogins";

export function NewSession({ open, onOpenChange, nodeId }: { open: boolean; onOpenChange(o: boolean): void; nodeId?: string }) {
  return (
    <Modal open={open} onOpenChange={onOpenChange} title="New session" description="A shell on a node over SSH, or inside a container on a node.">
      {open && <NewSessionForm nodeId={nodeId} onDone={() => onOpenChange(false)} />}
    </Modal>
  );
}

type Target = "node" | "container";
const OTHER = "\u0000other";

/** Mounted only while the dialog is open, so its initial state is the reset. */
function NewSessionForm({ nodeId, onDone }: { nodeId?: string; onDone(): void }) {
  const t = useTerminals();
  const me = useMe().data;
  const all = (useServers().data ?? []).filter((n) => n.status !== "revoked");
  const closed = closedElsewhere(useMyNodes().data, all);
  const [f, setF] = useState<{ target: Target; node: string; login: string; other: string; container: string }>(() => ({
    target: "node",
    node: nodeId ?? "",
    login: "",
    other: "",
    container: "",
  }));
  const set = (p: Partial<typeof f>) => setF((c) => ({ ...c, ...p }));

  // Containers need the node's agent online; SSH works to any enrolled node.
  const nodes = f.target === "container" ? all.filter((n) => n.status === "online") : all;
  const node = nodes.find((n) => n.id === f.node) ?? nodes[0];

  const logins = useServerLogins(f.target === "node" ? node?.id : undefined);
  const access = useMyNodeAccess(f.target === "node" ? node?.id : undefined);
  const choice = accountChoice(
    access.data,
    { saved: logins.data?.saved ?? logins.data?.logins ?? [], discovered: logins.data?.discovered ?? [], recent: node ? recentLogins(node.id) : [] },
    t.prefs.lastLogin,
  );
  const accounts = choice.options.map((o) => o.login);
  const listing = !!node && f.target === "node" && (access.isPending || (!choice.limited && logins.isLoading));
  // The default of the login grants, else the last one used, else the first known one.
  const login = (choice.limited && !accounts.includes(f.login) ? "" : f.login) || choice.preselect || OTHER;
  const typed = login === OTHER ? f.other.trim() : login;

  const list = useContainerQuery<ContainerSummary[]>(node?.id ?? "", "list", f.target === "container" && !!node);
  const running = (list.data?.result ?? []).filter((c) => c.state === "running").sort((a, b) => a.name.localeCompare(b.name));
  const listError = list.error ? errorText(list.error) : list.data && list.data.status !== "succeeded" ? (list.data.error ?? "Docker is not available on this node.") : undefined;
  const container = running.find((c) => c.id === f.container) ?? running[0];

  const ready = !!node && (f.target === "node" ? !listing && !choice.blocked && VALID_LOGIN.test(typed) : !!container);

  return (
    <form
      className="space-y-4"
      onSubmit={(e) => {
        e.preventDefault();
        if (!ready || !node) return;
        if (f.target === "node") t.open(node, typed);
        else if (container) t.openContainer(node, { id: container.id, name: container.name });
        onDone();
      }}
    >
      <div className="grid grid-cols-2 gap-1 rounded-lg border border-line bg-panel-2 p-1" role="radiogroup" aria-label="Connect to">
        {(
          [
            ["node", Server, "Node", "SSH as an account on the node"],
            ["container", Container, "Container", "A shell inside a running container"],
          ] as const
        ).map(([id, Icon, label, body]) => (
          <button
            key={id}
            type="button"
            role="radio"
            aria-checked={f.target === id}
            onClick={() => set({ target: id, container: "" })}
            className={`flex items-start gap-2 rounded-md px-3 py-2 text-left transition ${f.target === id ? "bg-panel shadow-sm ring-1 ring-accent/40" : "text-muted hover:text-fg"}`}
          >
            <Icon className={`mt-0.5 size-4 shrink-0 ${f.target === id ? "text-accent" : ""}`} />
            <span className="min-w-0">
              <span className="block text-sm-dense font-medium">{label}</span>
              <span className="block text-2xs text-faint">{body}</span>
            </span>
          </button>
        ))}
      </div>

      <Field label="Node" hint={f.target === "container" ? "Only nodes whose agent is online." : undefined}>
        <Select value={node?.id ?? ""} onChange={(e) => set({ node: e.target.value, login: "", container: "" })} required>
          {nodes.length === 0 && <option value="">No nodes available</option>}
          {nodes.map((n) => (
            <option key={n.id} value={n.id}>
              {n.display_name || n.hostname} ({n.role}) — {n.status}
            </option>
          ))}
          {closed.map((n) => (
            <option key={n.id} value={n.id} data-hint={n.why} disabled>
              {n.name} — closed now
            </option>
          ))}
        </Select>
      </Field>

      {f.target === "node" && node && choice.blocked ? (
        <LoginBlocked reason={choice.blocked} nodeId={node.id} node={node.display_name || node.hostname} access={access.data?.node} onLeave={onDone} />
      ) : f.target === "node" ? (
        <Field
          label="Account"
          hint={
            choice.limited
              ? "The accounts your login grants give you on this node."
              : "Accounts saved for this node, reported by it, or used recently. Root login stays whatever the node's sshd allows."
          }
        >
          <Select value={login} onChange={(e) => set({ login: e.target.value })} disabled={!node || listing}>
            {listing && <option value={login}>Loading accounts…</option>}
            {!listing &&
              accounts.map((a) => (
                <option key={a} value={a}>
                  {a}
                </option>
              ))}
            {!listing && !choice.limited && <option value={OTHER}>Other account…</option>}
          </Select>
          <AccessEnds at={access.data?.node?.ends_at} />
          {access.isError && <p className="mt-1 text-xs text-warn">Could not check your login grants: {errorText(access.error)}. The server still checks the account.</p>}
          {!choice.limited && logins.error && <p className="mt-1 text-xs text-bad">Could not list accounts: {errorText(logins.error)}</p>}
          {!listing && !choice.limited && login === OTHER && (
            <Input
              className="mt-2 font-mono"
              aria-label="Account name"
              placeholder="e.g. deploy"
              value={f.other}
              onChange={(e) => set({ other: e.target.value })}
              pattern="[A-Za-z0-9_.][A-Za-z0-9_.\-]{0,31}"
              required
              autoFocus
            />
          )}
        </Field>
      ) : (
        <>
          <Field label="Container">
            <Select value={container?.id ?? ""} onChange={(e) => set({ container: e.target.value })} disabled={!node || list.isLoading || !running.length}>
              {list.isLoading ? (
                <option value="">Loading containers…</option>
              ) : running.length === 0 ? (
                <option value="">{listError ? "Containers unavailable" : "No running containers"}</option>
              ) : (
                running.map((c) => (
                  <option key={c.id} value={c.id}>
                    {c.name} — {c.image}
                  </option>
                ))
              )}
            </Select>
            {listError && <p className="mt-1 text-xs text-bad">{listError}</p>}
          </Field>
          <Field label="Account" hint="Container shells run as the container's own user (the image's USER, often root), the same as docker exec.">
            <Input value="Container default user" disabled readOnly />
          </Field>
        </>
      )}

      {f.target === "node" && me && !me.mfa && <p className="text-xs text-warn">SSH sessions require an MFA-verified sign-in.</p>}
      <div className="flex justify-end gap-2">
        <Button type="button" variant="ghost" onClick={onDone}>
          Cancel
        </Button>
        <Button type="submit" variant="primary" disabled={!ready}>
          <SquareTerminal className="size-4" /> Connect
        </Button>
      </div>
    </form>
  );
}
