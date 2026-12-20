// Secrets & registries (design/plans/mockups/secrets.html): the credential
// vault, the node logins Forge keeps for onboarding and repairs, and image
// registries. `/vault` and `/settings/registries` redirect here.
import { useNavigate, useSearch } from "@tanstack/react-router";
import { Box, KeyRound, Server, Trash2 } from "lucide-react";
import { useState } from "react";

import { useMyCapabilities } from "../api/access";
import { ApiError } from "../api/client";
import { useDeleteSecret, useSecrets } from "../api/hooks";
import type { SecretMeta } from "../api/types";
import type { SecretsTab } from "../app/router";
import { useCrumbs } from "../app/crumbs";
import { errorText, useToast } from "../app/toast";
import { DataTable, type Column } from "../components/ui/datatable";
import { FEmpty, Hint, PageHead, Pill, TabBar } from "../components/ui/forge";
import { Confirm, RowMenu, ago, time } from "../components/ui";
import { Credentials } from "../components/vault/Credentials";
import { RegistriesTab } from "../components/vault/Registries";

export function Secrets() {
  const search = useSearch({ from: "/secrets" });
  const navigate = useNavigate();
  // The vault and node logins need `vault`; registries were a server setting (`platform_settings`).
  const caps = useMyCapabilities().data;
  const vault = caps?.vault === true;
  const registries = caps?.platform_settings === true;
  const allowed: SecretsTab[] = [...(vault ? (["vault", "nodes"] as const) : []), ...(registries ? (["registries"] as const) : [])];
  const tab: SecretsTab = search.tab && allowed.includes(search.tab) ? search.tab : (allowed[0] ?? "vault");
  const secrets = useSecrets(vault);
  useCrumbs([{ label: "Secrets & registries" }]);

  return (
    <>
      <PageHead
        title="Secrets & registries"
        sub="Encrypted credentials for nodes, services and clusters, the logins Forge keeps for repairs, and the image registries nodes pull from."
        info={
          <>
            <p>Passwords are encrypted at rest and never appear in logs. Revealing one needs an MFA-verified sign-in and is recorded in the audit log.</p>
            <p>Registry tokens are write-only: Test logs in from the Forge server, so the token never reaches your browser.</p>
          </>
        }
      />
      <TabBar
        label="Secrets sections"
        value={tab}
        onChange={(t) => void navigate({ to: "/secrets", search: { tab: t }, replace: true })}
        tabs={[
          { id: "vault" as const, label: "Vault", icon: <KeyRound className="i" /> },
          { id: "nodes" as const, label: "Node logins", icon: <Server className="i" />, count: secrets.data?.length },
          { id: "registries" as const, label: "Registries", icon: <Box className="i" /> },
        ].filter((t) => allowed.includes(t.id))}
      />
      {tab === "vault" && vault && <Credentials />}
      {tab === "nodes" && vault && <NodeLogins />}
      {tab === "registries" && registries && <RegistriesTab />}
    </>
  );
}

/** Server logins Forge uses for onboarding and repairs; never shown, only deleted. */
function NodeLogins() {
  const secrets = useSecrets();
  const del = useDeleteSecret();
  const toast = useToast();
  const [deleting, setDeleting] = useState<SecretMeta | null>(null);
  const forbidden = secrets.error instanceof ApiError && secrets.error.status === 403;

  const columns: Column<SecretMeta>[] = [
    {
      id: "label",
      header: "Login",
      sort: (s) => s.label,
      cell: (s) => (
        <span className="mono nm trunc" title={s.label} style={{ userSelect: "all" }}>
          {s.label}
        </span>
      ),
    },
    { id: "kind", header: "Kind", sort: (s) => s.kind, cell: (s) => <span className="sm">{s.kind || "—"}</span> },
    {
      id: "retention",
      header: "Retention",
      sort: (s) => s.expires_at ?? Number.MAX_SAFE_INTEGER,
      cell: (s) => (s.expires_at ? <Pill tone="line" title={time(s.expires_at)}>auto-deletes {ago(s.expires_at)}</Pill> : <Pill tone="warn">kept for repairs</Pill>),
    },
    {
      id: "added",
      header: "Added",
      sort: (s) => -s.created_at,
      cell: (s) => (
        <span className="sm muted" title={time(s.created_at)}>
          {ago(s.created_at)}
        </span>
      ),
    },
    {
      id: "act",
      header: "",
      label: "Actions",
      right: true,
      width: "48px",
      cell: (s) => <RowMenu label={`Actions for ${s.label}`} actions={[{ label: "Delete login", icon: Trash2, danger: true, onSelect: () => setDeleting(s) }]} />,
    },
  ];

  if (forbidden) return <FEmpty icon={<KeyRound className="i" />} title="Admins only">Node logins are visible to workspace administrators.</FEmpty>;

  return (
    <div className="col">
      <Hint>Logins Forge uses to onboard and repair nodes over SSH. They are never shown. Temporary entries delete themselves after onboarding or within one hour.</Hint>
      <DataTable
        rows={secrets.isPending ? undefined : secrets.data}
        rowKey={(s) => s.id}
        columns={columns}
        loading={secrets.isPending}
        error={secrets.error}
        noun="logins"
        storageKey="node-logins"
        sort="-added"
        text={(s) => `${s.label} ${s.kind}`}
        quick={{ get: (s) => (s.expires_at ? "temporary" : "kept"), tone: (v) => (v === "kept" ? "warn" : "") }}
        empty={<FEmpty icon={<KeyRound className="i" />} title="Nothing stored">Logins appear here only while an onboarding job runs, or if you chose to keep one for repairs.</FEmpty>}
      />
      {deleting && (
        <Confirm
          open
          onOpenChange={(o) => !o && !del.isPending && setDeleting(null)}
          title={`Delete ${deleting.label}?`}
          body="Forge can no longer repair the node over SSH. Nodes keep working through their agents."
          confirmLabel="Delete"
          busy={del.isPending}
          onConfirm={() =>
            del.mutate(deleting.id, {
              onSuccess: () => {
                toast("Login deleted");
                setDeleting(null);
              },
              onError: (e) => toast(errorText(e), "error"),
            })
          }
        />
      )}
    </div>
  );
}
