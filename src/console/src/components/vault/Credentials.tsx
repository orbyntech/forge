import { useQueryClient } from "@tanstack/react-query";
import { Copy, Eye, EyeOff, KeyRound, Link2, Lock, Pencil, Plus, RefreshCw, Trash2, Wand2, X } from "lucide-react";
import { useEffect, useMemo, useState } from "react";

import { api, ApiError, post } from "../../api/client";
import { type VaultItem, useVaultItems, vaultKeys } from "../../api/vault";
import { useAllEnvironments,useServices, useClusters, useServers } from "../../api/hooks";
import { nodeName } from "../../api/types";
import { errorText, useToast } from "../../app/toast";
import { Button, Confirm, Drawer, Field, Input, RowMenu, type RowAction, Select, TextArea, ago, time, SecretInput } from "../ui";
import { DataTable, type Column } from "../ui/datatable";
import { FEmpty, Pill } from "../ui/forge";
import { COPY_BLOCKED, copyText } from "../../lib/clipboard";
import { shortId } from "../../lib/shortId";

export type { VaultItem };

const REVEAL_SECONDS = 30;
const KIND_LABEL = { node: "Node", service: "Service", cluster: "Cluster" } as const;

/** A strong random password from the browser's CSPRNG. */
export function generatePassword(length = 24) {
  const chars = "ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789!@#$%^&*-_=+";
  const out: string[] = [];
  const buf = new Uint32Array(1);
  while (out.length < length) {
    crypto.getRandomValues(buf);
    // Rejection sampling keeps the distribution uniform.
    if (buf[0]! < Math.floor(2 ** 32 / chars.length) * chars.length) out.push(chars[buf[0]! % chars.length]!);
  }
  return out.join("");
}

/** Credentials kept for people: platform admins only; passwords revealed on demand. */
export function Credentials({ linkFilter }: { linkFilter?: { kind: string; id: string } }) {
  const qc = useQueryClient();
  const toast = useToast();
  const items = useVaultItems();
  const [editing, setEditing] = useState<VaultItem | "new">();
  const [deleting, setDeleting] = useState<VaultItem>();
  const [revealed, setRevealed] = useState<Record<string, { password: string; until: number }>>({});
  const [, tick] = useState(0);

  // Hide revealed passwords again after REVEAL_SECONDS; drop them from memory.
  useEffect(() => {
    if (!Object.keys(revealed).length) return;
    const t = setInterval(() => {
      const now = Date.now();
      setRevealed((r) => Object.fromEntries(Object.entries(r).filter(([, v]) => v.until > now)));
      tick((n) => n + 1);
    }, 1000);
    return () => clearInterval(t);
  }, [revealed]);
  useEffect(() => () => setRevealed({}), []);

  const fetchPassword = async (i: VaultItem) => (await post<{ password: string }>(`/api/v1/vault/items/${i.id}/reveal`, {})).password;
  const reveal = async (i: VaultItem) => {
    try {
      const password = await fetchPassword(i);
      setRevealed((r) => ({ ...r, [i.id]: { password, until: Date.now() + REVEAL_SECONDS * 1000 } }));
    } catch (e) {
      toast(errorText(e), "error");
    }
  };
  const copyPassword = async (i: VaultItem) => {
    try {
      const pw = revealed[i.id]?.password ?? (await fetchPassword(i));
      if (await copyText(pw)) toast("Password copied. Clear your clipboard when you are done.");
      else toast(COPY_BLOCKED, "error");
    } catch (e) {
      toast(errorText(e), "error");
    }
  };
  const copy = (text: string, what: string) => void copyText(text).then((ok) => (ok ? toast(`${what} copied`) : toast(COPY_BLOCKED, "error")));

  const forbidden = items.error instanceof ApiError && items.error.status === 403;
  const hide = (id: string) => setRevealed((x) => Object.fromEntries(Object.entries(x).filter(([k]) => k !== id)));
  const rows = (items.data ?? []).filter((i) => !linkFilter || i.links.some((l) => l.kind === linkFilter.kind && l.id === linkFilter.id));
  const actionsOf = (i: VaultItem): RowAction[] => {
    const r = revealed[i.id];
    return [
      { label: r ? "Hide password" : "Reveal password", icon: r ? EyeOff : Eye, onSelect: () => (r ? hide(i.id) : void reveal(i)) },
      { label: "Copy password", icon: Copy, onSelect: () => void copyPassword(i) },
      { label: "Copy username", icon: Copy, hidden: !i.username, onSelect: () => copy(i.username, "Username") },
      { label: "Edit", icon: Pencil, onSelect: () => setEditing(i) },
      { label: "Delete", icon: Trash2, danger: true, onSelect: () => setDeleting(i) },
    ];
  };
  const columns: Column<VaultItem>[] = [
    {
      id: "name",
      header: "Name",
      sort: (i) => i.name.toLowerCase(),
      cell: (i) => (
        <span className="row">
          <span className="vlock" aria-hidden>
            <Lock className="i" />
          </span>
          <span style={{ minWidth: 0 }}>
            <b className="nm trunc" title={i.name}>
              {i.name}
            </b>
            {i.url && (
              <span className="xs faint mono trunc" style={{ display: "block", maxWidth: 260 }} title={i.url}>
                {i.url}
              </span>
            )}
          </span>
        </span>
      ),
    },
    {
      id: "user",
      header: "Username",
      sort: (i) => i.username,
      cell: (i) =>
        i.username ? (
          <button type="button" onClick={() => copy(i.username, "Username")} className="linkbtn mono sm" title="Copy username">
            {i.username} <Copy className="i" style={{ opacity: 0.6 }} />
          </button>
        ) : (
          <span className="faint">—</span>
        ),
    },
    {
      id: "password",
      header: "Password",
      cell: (i) => {
        const r = revealed[i.id];
        const left = r ? Math.max(0, Math.ceil((r.until - Date.now()) / 1000)) : 0;
        return r ? (
          <span className="row" style={{ gap: 6 }}>
            <code className="mono" style={{ userSelect: "all" }}>
              {r.password}
            </code>
            <span className="xs faint mono">{left}s</span>
            <button type="button" className="btn sm ghost" onClick={() => hide(i.id)} title="Hide" aria-label="Hide password">
              <EyeOff className="i" />
            </button>
          </span>
        ) : (
          <span className="row" style={{ gap: 4 }}>
            <span className="mono faint">••••••••</span>
            <button type="button" className="btn sm ghost" onClick={() => void reveal(i)} title="Reveal (needs MFA; audited)" aria-label={`Reveal password of ${i.name}`}>
              <Eye className="i" />
            </button>
          </span>
        );
      },
    },
    {
      id: "tags",
      header: "Tags",
      cell: (i) =>
        i.tags.length ? (
          <span className="row wrap" style={{ gap: 4 }}>
            {i.tags.map((t) => (
              <Pill key={t} tone="line">
                {t}
              </Pill>
            ))}
          </span>
        ) : (
          <span className="faint">—</span>
        ),
    },
    {
      id: "links",
      header: "Used by",
      sort: (i) => i.links.length,
      cell: (i) =>
        i.links.length ? (
          <span className="row wrap" style={{ gap: 4 }}>
            {i.links.map((l) => (
              <Pill key={`${l.kind}:${l.id}`} tone="acc">
                {KIND_LABEL[l.kind]}: {l.name}
              </Pill>
            ))}
          </span>
        ) : (
          <span className="faint">—</span>
        ),
    },
    {
      id: "updated",
      header: "Changed",
      sort: (i) => -i.updated_at,
      cell: (i) => (
        <span className="sm muted" title={`Updated ${time(i.updated_at)} · password changed ${ago(i.rotated_at)}`}>
          {ago(i.updated_at)}
        </span>
      ),
    },
    { id: "act", header: "", label: "Actions", right: true, width: "48px", cell: (i) => <RowMenu actions={actionsOf(i)} label={`Actions for ${i.name}`} /> },
  ];

  if (forbidden)
    return (
      <FEmpty icon={<KeyRound className="i" />} title="Platform administrators only">
        The credential vault is limited to platform administrators with an MFA-verified sign-in.
      </FEmpty>
    );

  return (
    <>
      <DataTable
        rows={items.isPending ? undefined : rows}
        rowKey={(i) => i.id}
        columns={columns}
        loading={items.isPending}
        error={items.error}
        noun="credentials"
        storageKey="vault-items"
        sort="name"
        placeholder="Search name, user, URL, tag or link"
        text={(i) => `${i.name} ${i.username} ${i.url} ${i.tags.join(" ")} ${i.links.map((l) => l.name).join(" ")}`}
        facets={[
          { label: "Linked to", get: (i) => (i.links.length ? KIND_LABEL[i.links[0]?.kind ?? "node"] : "Not linked") },
          { label: "Tag", get: (i) => i.tags[0] ?? null },
        ]}
        actions={
          <button type="button" className="btn sm pri" onClick={() => setEditing("new")} title="New credential">
            <Plus className="i" />
            <span>Credential</span>
          </button>
        }
        empty={
          <FEmpty icon={<KeyRound className="i" />} title="No credentials yet" action={<button type="button" className="btn pri" onClick={() => setEditing("new")}><Plus className="i" />New credential</button>}>
            Store accounts for nodes, services and clusters. Passwords are encrypted and shown only to platform administrators after an MFA check.
          </FEmpty>
        }
      />

      {editing && (
        <ItemEditor
          item={editing === "new" ? undefined : editing}
          preset={linkFilter}
          onClose={() => setEditing(undefined)}
          onSaved={() => {
            setEditing(undefined);
            void qc.invalidateQueries({ queryKey: vaultKeys.items });
          }}
        />
      )}
      <Confirm
        open={!!deleting}
        onOpenChange={(o) => !o && setDeleting(undefined)}
        title={`Delete “${deleting?.name}”?`}
        body="The password is destroyed. This cannot be undone."
        confirmLabel="Delete"
        onConfirm={async () => {
          if (!deleting) return;
          try {
            await api("DELETE", `/api/v1/vault/items/${deleting.id}`);
            toast("Credential deleted");
            setDeleting(undefined);
            void qc.invalidateQueries({ queryKey: vaultKeys.items });
          } catch (e) {
            toast(errorText(e), "error");
          }
        }}
      />
    </>
  );
}

function ItemEditor({ item, preset, onClose, onSaved }: { item?: VaultItem; preset?: { kind: string; id: string }; onClose: () => void; onSaved: () => void }) {
  const toast = useToast();
  const nodesQ = useServers();
  const nodes = useMemo(() => nodesQ.data ?? [], [nodesQ.data]);
  const clustersQ = useClusters();
  const clusters = useMemo(() => clustersQ.data ?? [], [clustersQ.data]);
  const appsQ = useServices();
  const apps = useMemo(() => appsQ.data ?? [], [appsQ.data]);
  const environmentsQ = useAllEnvironments();
  const environments = useMemo(() => environmentsQ.data ?? [], [environmentsQ.data]);
  const [f, setF] = useState({
    name: item?.name ?? "",
    username: item?.username ?? "",
    password: "",
    url: item?.url ?? "",
    notes: item?.notes ?? "",
    tags: item?.tags ?? [],
    links: item?.links.map(({ kind, id }) => ({ kind, id })) ?? (preset ? [preset] : []),
  });
  const [tagInput, setTagInput] = useState("");
  const [show, setShow] = useState(false);
  const [busy, setBusy] = useState(false);
  const [pick, setPick] = useState("");

  const targets = useMemo(
    () => [
      ...clusters.map((c) => ({ kind: "cluster", id: c.id, name: c.name })),
      ...nodes.filter((n) => n.status !== "revoked").map((n) => ({ kind: "node", id: n.id, name: nodeName(n) })),
      ...apps.map((a) => ({ kind: "service", id: a.id, name: `${a.name}.${environments.find((n) => n.id === a.environment_id)?.name ?? a.environment_name ?? ""}` })),
    ],
    [clusters, nodes, apps, environments],
  );
  const nameOf = (k: string, id: string) => targets.find((t) => t.kind === k && t.id === id)?.name ?? shortId(id);
  const addTag = () => {
    const t = tagInput.trim().toLowerCase().replace(/,$/, "");
    if (t && !f.tags.includes(t)) setF({ ...f, tags: [...f.tags, t] });
    setTagInput("");
  };

  return (
    <Drawer open onOpenChange={(o) => !o && onClose()} title={item ? `Edit “${item.name}”` : "New credential"} sub="Only platform administrators see the vault. The password is encrypted; everything else is searchable metadata.">
      <form
        className="space-y-4"
        onSubmit={async (e) => {
          e.preventDefault();
          setBusy(true);
          const body = { ...f, password: f.password || undefined };
          try {
            if (item) await api("PUT", `/api/v1/vault/items/${item.id}`, body);
            else await post("/api/v1/vault/items", body);
            toast(item ? "Credential updated" : "Credential saved");
            onSaved();
          } catch (err) {
            toast(errorText(err), "error");
          } finally {
            setBusy(false);
          }
        }}
      >
        <div className="grid gap-3 sm:grid-cols-2">
          <Field label="Name">
            <Input required autoFocus maxLength={100} value={f.name} onChange={(e) => setF({ ...f, name: e.target.value })} placeholder="Postgres root on db-1" />
          </Field>
          <Field label="Username">
            <Input maxLength={200} autoComplete="off" value={f.username} onChange={(e) => setF({ ...f, username: e.target.value })} placeholder="root" />
          </Field>
        </div>
        <Field label={item ? "New password" : "Password"} hint={item ? "Leave empty to keep the current password. Entering one rotates it." : undefined}>
          <div className="flex gap-2">
            <SecretInput
              shown={show}
              required={!item}
              maxLength={4096}
              className="font-mono"
              value={f.password}
              onChange={(e) => setF({ ...f, password: e.target.value })}
            />
            <Button type="button" variant="ghost" onClick={() => setShow((s) => !s)} title={show ? "Hide" : "Show"}>
              {show ? <EyeOff className="size-4" /> : <Eye className="size-4" />}
            </Button>
            <Button
              type="button"
              onClick={() => {
                setF({ ...f, password: generatePassword() });
                setShow(true);
              }}
            >
              <Wand2 className="size-4" /> Generate
            </Button>
          </div>
        </Field>
        <Field label="URL" hint="Optional: https://, ssh:// or rdp://">
          <Input className="font-mono" maxLength={500} value={f.url} onChange={(e) => setF({ ...f, url: e.target.value })} placeholder="ssh://db-1.internal" />
        </Field>
        <Field label="Tags" hint="Press Enter or comma to add.">
          <div className="flex flex-wrap items-center gap-1.5 rounded-md border border-line bg-panel px-2 py-1.5">
            {f.tags.map((t) => (
              <span key={t} className="inline-flex items-center gap-1 rounded bg-panel-2 px-1.5 py-0.5 text-xs">
                {t}
                <button type="button" onClick={() => setF({ ...f, tags: f.tags.filter((x) => x !== t) })} aria-label={`Remove ${t}`}>
                  <X className="size-3" />
                </button>
              </span>
            ))}
            <input
              data-bare className="min-w-[120px] flex-1 bg-transparent py-0.5 outline-none"
              value={tagInput}
              onChange={(e) => setTagInput(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter" || e.key === ",") {
                  e.preventDefault();
                  addTag();
                }
              }}
              onBlur={addTag}
              placeholder="prod, database"
            />
          </div>
        </Field>
        <Field label="Linked to" hint="The nodes, services or clusters this account belongs to.">
          <div className="space-y-2">
            <div className="flex flex-wrap gap-1.5">
              {f.links.map((l) => (
                <span key={`${l.kind}:${l.id}`} className="inline-flex items-center gap-1 rounded bg-accent-soft px-1.5 py-0.5 text-xs text-accent">
                  <Link2 className="size-3" /> {KIND_LABEL[l.kind as keyof typeof KIND_LABEL]}: {nameOf(l.kind, l.id)}
                  <button type="button" onClick={() => setF({ ...f, links: f.links.filter((x) => !(x.kind === l.kind && x.id === l.id)) })} aria-label="Remove link">
                    <X className="size-3" />
                  </button>
                </span>
              ))}
              {f.links.length === 0 && <span className="text-xs text-faint">Not linked</span>}
            </div>
            <Select
              value={pick}
              onChange={(e) => {
                const [k, id] = e.target.value.split(":");
                if (k && id && !f.links.some((l) => l.kind === k && l.id === id)) setF({ ...f, links: [...f.links, { kind: k as "node", id }] });
                setPick("");
              }}
            >
              <option value="">Add a link…</option>
              {(["cluster", "node", "service"] as const).map((k) => (
                <optgroup key={k} label={`${KIND_LABEL[k]}s`}>
                  {targets
                    .filter((t) => t.kind === k)
                    .map((t) => (
                      <option key={t.id} value={`${t.kind}:${t.id}`}>
                        {t.name}
                      </option>
                    ))}
                </optgroup>
              ))}
            </Select>
          </div>
        </Field>
        <Field label="Notes" hint="Not encrypted: do not put secrets here.">
          <TextArea rows={3} maxLength={4000} className="font-sans text-sm-dense" value={f.notes} onChange={(e) => setF({ ...f, notes: e.target.value })} />
        </Field>
        <div className="flex justify-end gap-2">
          <Button type="button" variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button type="submit" variant="primary" disabled={busy}>
            {item ? (f.password ? <><RefreshCw className="size-4" /> Save and rotate</> : "Save") : "Save credential"}
          </Button>
        </div>
      </form>
    </Drawer>
  );
}
