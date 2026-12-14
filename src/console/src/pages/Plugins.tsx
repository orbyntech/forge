import { Loader2, Pin, PinOff, PlugZap, Power, PowerOff } from "lucide-react";
import { useState } from "react";

import { ApiError } from "../api/client";
import { usePluginAction, usePlugins } from "../api/hooks";
import type { Plugin } from "../api/types";
import { useCrumbs } from "../app/crumbs";
import { errorText, useToast } from "../app/toast";
import { SettingsTabs } from "../components/SettingsTabs";
import { DataTable, type Column } from "../components/ui/datatable";
import { FEmpty, PageHead, Pill, StatusBadge } from "../components/ui/forge";
import { Confirm, ago, time } from "../components/ui";

type PluginAction = "enable" | "disable" | "pin" | "unpin";

/** Installed plugins: enable, disable (confirmed), release from quarantine, pin the version. */
export function Plugins() {
  useCrumbs([{ label: "Settings", to: "/settings" }, { label: "Plugins" }]);
  const plugins = usePlugins();
  const act = usePluginAction();
  const toast = useToast();
  const [busy, setBusy] = useState<string | null>(null);
  const [disabling, setDisabling] = useState<Plugin | null>(null);
  const forbidden = plugins.error instanceof ApiError && plugins.error.status === 403;
  const run = (id: string, action: PluginAction, done?: () => void) => {
    setBusy(`${id}:${action}`);
    act.mutate(
      { id, action },
      {
        onSuccess: () => {
          toast(`${id}: ${action === "pin" ? "pinned" : action === "unpin" ? "unpinned" : `${action}d`}`);
          done?.();
        },
        onError: (e) => toast(errorText(e), "error"),
        onSettled: () => setBusy(null),
      },
    );
  };
  const spin = (id: string, a: PluginAction) => busy === `${id}:${a}`;

  const columns: Column<Plugin>[] = [
    {
      id: "plugin",
      header: "Plugin",
      sort: (p) => p.plugin_id,
      cell: (p) => (
        <div style={{ minWidth: 0 }}>
          <b className="mono nm">{p.plugin_id}</b>
          <div className="xs faint">by {p.publisher || "—"}</div>
          {p.quarantine_reason && <div className="xs t-bad">{p.quarantine_reason}</div>}
        </div>
      ),
    },
    {
      id: "version",
      header: "Version",
      sort: (p) => p.version,
      cell: (p) => (
        <span className="row" style={{ gap: 4 }}>
          <span className="mono xs">{p.version || "—"}</span>
          {p.pinned && <Pill tone="acc">pinned</Pill>}
        </span>
      ),
    },
    { id: "state", header: "State", sort: (p) => p.state, cell: (p) => <StatusBadge status={p.state} tone={p.state === "quarantined" ? "bad" : p.state === "disabled" ? "warn" : undefined} /> },
    {
      id: "perms",
      header: "Permissions",
      cell: (p) =>
        p.approved_permissions.length ? (
          <span className="row wrap" style={{ gap: 4 }}>
            {p.approved_permissions.map((x) => (
              <Pill key={x} tone="line">
                {x}
              </Pill>
            ))}
          </span>
        ) : (
          <span className="faint">—</span>
        ),
    },
    { id: "faults", header: "Faults", right: true, sort: (p) => p.fault_count, cell: (p) => <span className={`mono xs ${p.fault_count ? "t-bad" : ""}`}>{p.fault_count}</span> },
    {
      id: "updated",
      header: "Updated",
      sort: (p) => -p.updated_at,
      cell: (p) => (
        <span className="sm muted" title={time(p.updated_at)}>
          {ago(p.updated_at)}
        </span>
      ),
    },
    {
      id: "act",
      header: "",
      label: "Actions",
      right: true,
      cell: (p) => (
        <span className="row" style={{ justifyContent: "flex-end", gap: 4 }}>
          {p.state === "enabled" ? (
            <button type="button" className="btn sm" onClick={() => setDisabling(p)}>
              <PowerOff className="i" />
              <span className="hide-phone">Disable</span>
            </button>
          ) : (
            <button type="button" className="btn sm" disabled={spin(p.plugin_id, "enable")} onClick={() => run(p.plugin_id, "enable")}>
              {spin(p.plugin_id, "enable") ? <Loader2 className="i animate-spin" /> : <Power className="i" />}
              <span className="hide-phone">{p.state === "quarantined" ? "Release" : "Enable"}</span>
            </button>
          )}
          <button
            type="button"
            className="btn sm ghost"
            title={p.pinned ? "Unpin: follow new releases" : "Pin this version"}
            aria-label={p.pinned ? `Unpin ${p.plugin_id}` : `Pin ${p.plugin_id}`}
            onClick={() => run(p.plugin_id, p.pinned ? "unpin" : "pin")}
          >
            {p.pinned ? <PinOff className="i" /> : <Pin className="i" />}
          </button>
        </span>
      ),
    },
  ];

  return (
    <>
      <PageHead
        title="Plugins"
        sub="Signed WebAssembly extensions in a sandbox with fuel, memory and time budgets. A plugin can only do what both it and the invoking user are allowed to do."
      />
      <SettingsTabs />
      {forbidden ? (
        <FEmpty icon={<PlugZap className="i" />} title="You can't view plugins">
          Managing plugins needs a platform admin with MFA.
        </FEmpty>
      ) : (
        <DataTable
          rows={plugins.isPending ? undefined : plugins.data}
          rowKey={(p) => p.plugin_id}
          columns={columns}
          loading={plugins.isPending}
          error={plugins.error}
          noun="plugins"
          storageKey="plugins"
          sort="plugin"
          text={(p) => `${p.plugin_id} ${p.publisher} ${p.approved_permissions.join(" ")}`}
          quick={{ get: (p) => p.state, tone: (v) => (v === "enabled" ? "ok" : v === "quarantined" ? "bad" : v === "disabled" ? "warn" : "") }}
          empty={
            <FEmpty icon={<PlugZap className="i" />} title="No plugins installed">
              Install signed packages with <span className="mono">forge plugin install</span>. Managing plugins needs a platform admin with MFA.
            </FEmpty>
          }
        />
      )}
      {disabling && (
        <Confirm
          open
          onOpenChange={(o) => !o && setDisabling(null)}
          title={`Disable ${disabling.plugin_id}?`}
          body="Its pages, checks and actions stop right away, for everyone. Its data and settings stay; enable it again to resume."
          confirmLabel="Disable"
          busy={spin(disabling.plugin_id, "disable")}
          onConfirm={() => run(disabling.plugin_id, "disable", () => setDisabling(null))}
        />
      )}
    </>
  );
}
