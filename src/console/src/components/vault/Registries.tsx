// Secrets › Registries: container registry logins nodes use to pull and push
// images (D-157). The secret is write-only; Test logs in from the server and
// stores the result (`last_status`, `last_checked`).
import { Cloud, Container, GitBranch, KeyRound, Loader2, Package, Pencil, Plus, Server, Trash2, Zap } from "lucide-react";
import { type ReactNode, useState } from "react";

import { ApiError } from "../../api/client";
import { REGISTRY_KINDS, type Registry, type RegistryBody, type RegistryForm, type RegistryKind, registryBody, useCreateRegistry, useDeleteRegistry, useRegistries, useTestRegistry, useUpdateRegistry } from "../../api/registries";
import { errorText, useToast } from "../../app/toast";
import { DataTable, type Column } from "../ui/datatable";
import { FEmpty, type FTone, Hint, StatusBadge } from "../ui/forge";
import { Confirm, CopyIcon, Drawer, RowMenu, type RowAction, Switch, ago, time } from "../ui";

/** Tone per test result the server records: `ok`, `unauthorized`, `unreachable` or `error`. */
const REGISTRY_TONE: Partial<Record<string, FTone>> = { ok: "ok", unauthorized: "bad", unreachable: "warn", error: "bad" };

const KIND: Record<RegistryKind, { label: string; icon: ReactNode; host: string; placeholder: string }> = {
  docker_hub: { label: "Docker Hub", icon: <Container className="i" />, host: "docker.io", placeholder: "docker.io" },
  ghcr: { label: "GitHub (GHCR)", icon: <Package className="i" />, host: "ghcr.io", placeholder: "ghcr.io" },
  gitlab: { label: "GitLab", icon: <GitBranch className="i" />, host: "registry.gitlab.com", placeholder: "registry.gitlab.com" },
  ecr: { label: "Amazon ECR", icon: <Cloud className="i" />, host: "", placeholder: "<account>.dkr.ecr.<region>.amazonaws.com" },
  custom: { label: "Other (v2 API)", icon: <Server className="i" />, host: "", placeholder: "registry.example.com:5000" },
};

type Dialog = { kind: "add" } | { kind: "edit"; r: Registry } | { kind: "delete"; r: Registry };

/** The registry list with add, edit, test and delete. */
export function RegistriesTab() {
  const q = useRegistries();
  const del = useDeleteRegistry();
  const test = useTestRegistry();
  const toast = useToast();
  const [dialog, setDialog] = useState<Dialog | null>(null);
  const [testing, setTesting] = useState<string | null>(null);
  const close = () => setDialog(null);
  const missing = q.error instanceof ApiError && (q.error.status === 404 || q.error.status === 405);

  const runTest = (r: Registry) => {
    setTesting(r.id);
    test.mutate(r.id, {
      onSuccess: (t) => toast(t.ok ? `${r.host}: login succeeded` : `${r.host}: ${t.message || "login failed"}`, t.ok ? undefined : "error"),
      onError: (e) => toast(e instanceof ApiError && e.status === 404 ? "This Forge server cannot test registries yet. Update Forge." : errorText(e), "error"),
      onSettled: () => setTesting(null),
    });
  };

  const actionsOf = (r: Registry): RowAction[] => [
    { label: "Test login", icon: Zap, onSelect: () => runTest(r) },
    { label: "Edit…", icon: Pencil, tone: "accent", onSelect: () => setDialog({ kind: "edit", r }) },
    { label: "Delete…", icon: Trash2, danger: true, onSelect: () => setDialog({ kind: "delete", r }) },
  ];

  const columns: Column<Registry>[] = [
    {
      id: "host",
      header: "Registry",
      sort: (r) => r.host,
      cell: (r) => (
        <span className="row">
          <span className="muted">{KIND[r.kind].icon}</span>
          <span style={{ minWidth: 0 }}>
            <span className="row" style={{ gap: 4 }}>
              <span className="mono nm trunc" title={r.host} style={{ userSelect: "all" }}>
                {r.host || "—"}
              </span>
              {r.host && <CopyIcon text={r.host} label="Copy host" />}
            </span>
            <span className="xs faint trunc" style={{ display: "block" }} title={r.name}>
              {r.name || KIND[r.kind].label}
            </span>
          </span>
        </span>
      ),
    },
    { id: "kind", header: "Provider", sort: (r) => KIND[r.kind].label, hidden: true, cell: (r) => <span className="sm">{KIND[r.kind].label}</span> },
    {
      id: "user",
      header: "User",
      sort: (r) => r.username,
      cell: (r) => (
        <span className="mono sm muted trunc" title={r.username}>
          {r.username || "—"}
        </span>
      ),
    },
    {
      id: "push",
      header: "Push",
      sort: (r) => (r.allow_push ? 0 : 1),
      cell: (r) => (r.allow_push ? <span className="sm">allowed</span> : <span className="faint">—</span>),
    },
    {
      id: "status",
      header: "Status",
      sort: (r) => r.last_status ?? "",
      cell: (r) =>
        r.last_status ? (
          <span title={r.last_checked ? `Tested ${time(r.last_checked)}` : undefined}>
            <StatusBadge status={r.last_status} tone={REGISTRY_TONE[r.last_status]} />
          </span>
        ) : (
          <span className="xs faint">not tested</span>
        ),
    },
    {
      id: "checked",
      header: "Checked",
      sort: (r) => -(r.last_checked ?? 0),
      cell: (r) =>
        r.last_checked ? (
          <span className="sm muted" title={time(r.last_checked)}>
            {ago(r.last_checked)}
          </span>
        ) : (
          <span className="faint">—</span>
        ),
    },
    {
      id: "updated",
      header: "Updated",
      hidden: true,
      sort: (r) => -(r.updated_at ?? 0),
      cell: (r) => (r.updated_at ? <span className="sm muted" title={time(r.updated_at)}>{ago(r.updated_at)}</span> : <span className="faint">—</span>),
    },
    {
      id: "act",
      header: "",
      label: "Actions",
      right: true,
      cell: (r) => (
        <span className="row" style={{ justifyContent: "flex-end", gap: 4 }}>
          <button type="button" className="btn sm" onClick={() => runTest(r)} disabled={testing === r.id} title="Log in from the Forge server with the stored token">
            {testing === r.id ? <Loader2 className="i animate-spin" /> : <Zap className="i" />}
            <span className="hide-phone">Test</span>
          </button>
          <RowMenu actions={actionsOf(r)} label={`Actions for ${r.host}`} />
        </span>
      ),
    },
  ];

  if (missing) return <Hint tone="warn">This Forge server does not offer registries yet. Update Forge to use them.</Hint>;

  return (
    <>
      <DataTable
        rows={q.isPending ? undefined : q.data}
        rowKey={(r) => r.id}
        columns={columns}
        loading={q.isPending}
        error={q.error}
        noun="registries"
        storageKey="registries"
        sort="host"
        placeholder="Search host, name or user"
        text={(r) => `${r.host} ${r.name} ${r.username} ${KIND[r.kind].label}`}
        quick={{ get: (r) => r.last_status ?? "not tested", tone: (v) => (v === "ok" ? "ok" : v === "not tested" ? "" : "bad") }}
        facets={[{ label: "Provider", get: (r) => KIND[r.kind].label }]}
        actions={
          <button type="button" className="btn sm pri" onClick={() => setDialog({ kind: "add" })} title="Add registry">
            <Plus className="i" />
            <span>Registry</span>
          </button>
        }
        empty={
          <FEmpty icon={<KeyRound className="i" />} title="No registries" action={<button type="button" className="btn pri" onClick={() => setDialog({ kind: "add" })}><Plus className="i" />Add registry</button>}>
            Add one to pull private images and to push images from a node's Docker tab.
          </FEmpty>
        }
      />

      {dialog?.kind === "add" && <RegistryDrawer onClose={close} />}
      {dialog?.kind === "edit" && <RegistryDrawer existing={dialog.r} onClose={close} />}
      {dialog?.kind === "delete" && (
        <Confirm
          open
          onOpenChange={(o) => !o && !del.isPending && close()}
          title={`Delete ${dialog.r.name || dialog.r.host}?`}
          body={
            <>
              Forge forgets the login for <span className="mono">{dialog.r.host}</span>. Pulls of private images from it and pushes to it fail until you add it again. Images already on
              nodes and running containers are not affected.
            </>
          }
          confirmLabel="Delete"
          busy={del.isPending}
          onConfirm={() =>
            del.mutate(dialog.r.id, {
              onSuccess: () => {
                toast(`Deleted ${dialog.r.name || dialog.r.host}`);
                close();
              },
              onError: (e) => toast(errorText(e), "error"),
            })
          }
        />
      )}
    </>
  );
}

function RegistryDrawer({ existing, onClose }: { existing?: Registry; onClose: () => void }) {
  const create = useCreateRegistry();
  const update = useUpdateRegistry();
  const toast = useToast();
  const [form, setForm] = useState<RegistryForm>({
    name: existing?.name ?? "",
    kind: existing?.kind ?? "ghcr",
    host: existing?.host ?? KIND.ghcr.host,
    username: existing?.username ?? "",
    secret: "",
    allow_push: existing?.allow_push ?? false,
  });
  const [error, setError] = useState<unknown>();
  const busy = create.isPending || update.isPending;
  const locked = form.kind === "docker_hub";
  const set = (p: Partial<RegistryBody>) => setForm((f) => ({ ...f, ...p }));
  const valid = !!(form.name.trim() && form.host.trim() && form.username.trim() && (existing || form.secret));

  const submit = () => {
    setError(undefined);
    const body = registryBody(form);
    const done = {
      onSuccess: () => {
        toast(existing ? `Saved ${body.name}` : `Added ${body.name}. Use Test to check the login.`);
        onClose();
      },
      onError: (e: unknown) => setError(e),
    };
    if (existing) update.mutate({ id: existing.id, body }, done);
    else create.mutate(body, done);
  };

  const errMsg =
    error instanceof ApiError && error.status === 409
      ? `A registry for ${form.host.trim()} already exists. Edit that one instead.`
      : error instanceof ApiError && error.status === 422
        ? errorText(error) || "Docker Hub's host must be docker.io."
        : error
          ? errorText(error)
          : undefined;

  return (
    <Drawer
      open
      onOpenChange={(o) => !o && !busy && onClose()}
      title={existing ? `Edit ${existing.name || existing.host}` : "Add registry"}
      sub="Image registries"
      footer={
        <>
          <span className="grow" />
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          <button type="submit" form="registry-form" className="btn pri" disabled={busy || !valid}>
            {busy && <Loader2 className="i animate-spin" />}
            {existing ? "Save" : "Add registry"}
          </button>
        </>
      }
    >
      <form
        id="registry-form"
        onSubmit={(e) => {
          e.preventDefault();
          if (valid) submit();
        }}
      >
        <div className="field">
          <label>Provider</label>
          <div className="grid g3">
            {REGISTRY_KINDS.map((k) => (
              <button
                key={k}
                type="button"
                className={`pick ${form.kind === k ? "on" : ""}`}
                // Room on the right for the selected check mark, so a long label wraps instead of running under it.
                style={{ padding: "10px 34px 10px 10px", font: "inherit", textAlign: "left" }}
                aria-pressed={form.kind === k}
                onClick={() => set({ kind: k, host: KIND[k].host || (form.kind === k ? form.host : "") })}
              >
                <b className="min-w-0 break-words" style={{ fontSize: 12.5 }}>
                  {KIND[k].label}
                </b>
              </button>
            ))}
          </div>
        </div>
        <div className="field">
          <label htmlFor="rg-host">Registry host</label>
          <input id="rg-host" className="input mono" value={form.host} onChange={(e) => set({ host: e.target.value })} placeholder={KIND[form.kind].placeholder} disabled={locked} required spellCheck={false} />
          <span className="help">{locked ? "Docker Hub always uses docker.io." : "Host name, with a port if it is not 443. No scheme or path."}</span>
        </div>
        <div className="field">
          <label htmlFor="rg-name">Name</label>
          <input id="rg-name" className="input" value={form.name} onChange={(e) => set({ name: e.target.value })} placeholder="Company GHCR" maxLength={80} required />
        </div>
        <div className="grid g2">
          <div className="field">
            <label htmlFor="rg-user">Username</label>
            <input id="rg-user" className="input mono" value={form.username} onChange={(e) => set({ username: e.target.value })} autoComplete="off" spellCheck={false} required placeholder="robot account" />
            {form.kind === "ecr" && <span className="help">Use AWS for ECR.</span>}
          </div>
          <div className="field">
            <label htmlFor="rg-secret">Password or token</label>
            <input
              id="rg-secret"
              className="input mono"
              type="password"
              value={form.secret}
              onChange={(e) => set({ secret: e.target.value })}
              autoComplete="new-password"
              placeholder={existing ? "Leave empty to keep" : undefined}
              required={!existing}
            />
          </div>
        </div>
        <div className="field">
          <Switch checked={form.allow_push} onChange={(v) => set({ allow_push: v })} label="Allow push" title="Let Forge push images to this registry (also needs registry.manage)" />
          <span className="help">Pushes from a node's Docker tab go only to registries that allow them. The token needs write rights.</span>
        </div>
        <Hint>
          Use a token limited to the repositories nodes need (read, plus write to push). It is stored encrypted and never shown again.
          {form.kind === "ecr" && " ECR tokens expire after 12 hours; update the token before then."}
        </Hint>
        {errMsg && (
          <div className="mt">
            <Hint tone="bad">{errMsg}</Hint>
          </div>
        )}
      </form>
    </Drawer>
  );
}
