// What an alert rule watches: a kind of resource, and all or chosen ones.
import { X } from "lucide-react";

import type { RuleScopeKind } from "../../api/alerts";
import { serviceWithContext, useEnvPaths } from "../../api/envPaths";
import { useInstallations, useServers, useServices } from "../../api/hooks";
import { useCertificates, useSites } from "../../api/ingress";
import { nodeName } from "../../api/types";
import { errorText } from "../../app/toast";
import { siteCertificates } from "../../lib/certificates";
import { versionLabel } from "../../lib/packageVersion";
import { Field, Select, Skeleton, short } from "../ui";
import { FormError } from "./parts";

export const SCOPES: { id: RuleScopeKind; label: string; one: string; all: string }[] = [
  { id: "servers", label: "Nodes", one: "a node", all: "All nodes" },
  { id: "services", label: "Services", one: "a service", all: "All services" },
  { id: "installations", label: "Databases and packages", one: "a database or package", all: "All databases and packages" },
  { id: "certificates", label: "Certificates", one: "a certificate", all: "All certificates" },
];

/** Which kind of resource the rule watches, and which ones: "All …" or chosen ones as chips. */
export function ScopePicker({
  kind,
  ids,
  allowed,
  onChange,
}: {
  kind: RuleScopeKind;
  ids: string[];
  allowed?: RuleScopeKind[];
  onChange: (kind: RuleScopeKind, ids: string[]) => void;
}) {
  const nodes = useServers();
  const apps = useServices(undefined, undefined, kind === "services");
  const envPaths = useEnvPaths();
  const installs = useInstallations();
  const certs = useCertificates(kind === "certificates");
  const sites = useSites(kind === "certificates");
  const host = (id: string) => {
    const n = (nodes.data ?? []).find((x) => x.id === id);
    return n ? nodeName(n) : short(id);
  };
  const items =
    kind === "servers"
      ? (nodes.data ?? []).map((n) => ({ id: n.id, label: nodeName(n) }))
      : kind === "services"
        ? (apps.data ?? []).map((a) => ({ id: a.id, label: serviceWithContext(a.name, envPaths.of(a.environment_id)) }))
        : kind === "installations"
          ? (installs.data ?? []).map((i) => ({ id: i.id, label: `${i.package} ${versionLabel(i)} on ${host(i.server_id)}` }))
          : [...(certs.data ?? []).map((c) => ({ id: c.id, label: c.name })), ...siteCertificates(sites.data ?? [], host).map((c) => ({ id: c.id, label: c.name }))];
  const bothCerts = { isLoading: certs.isLoading || sites.isLoading, isError: certs.isError || sites.isError, error: certs.error ?? sites.error };
  const q = kind === "servers" ? nodes : kind === "services" ? apps : kind === "installations" ? installs : bothCerts;
  const scope = SCOPES.find((s) => s.id === kind);
  const label = (id: string) => items.find((i) => i.id === id)?.label ?? `${short(id)} (not found)`;
  const rest = items.filter((i) => !ids.includes(i.id));
  return (
    <div className="grid gap-3 sm:grid-cols-[200px_1fr]">
      <Field label="Kind">
        <Select value={kind} onChange={(e) => onChange(e.target.value as RuleScopeKind, [])}>
          {SCOPES.filter((s) => !allowed || allowed.includes(s.id) || s.id === kind).map((s) => (
            <option key={s.id} value={s.id}>
              {s.label}
            </option>
          ))}
        </Select>
      </Field>
      <div className="min-w-0 space-y-1.5">
        <span className="block text-xs font-medium text-muted">{scope?.label ?? kind}</span>
        <div className="flex min-w-0 flex-wrap items-center gap-1.5">
          {ids.length === 0 ? (
            <span className="inline-flex items-center rounded-md border border-accent bg-accent-soft px-2 py-0.5 text-xs text-accent">{scope?.all ?? "All"}, including ones added later</span>
          ) : (
            <>
              <button type="button" className="rounded-md border border-line px-2 py-0.5 text-xs text-muted hover:text-fg" onClick={() => onChange(kind, [])}>
                {scope?.all ?? "All"}
              </button>
              {ids.map((id) => (
                <span key={id} className="inline-flex max-w-[220px] min-w-0 items-center gap-1 rounded-md border border-line bg-panel-2 py-0.5 pr-0.5 pl-2 text-xs">
                  <span className="truncate" title={label(id)}>
                    {label(id)}
                  </span>
                  <button type="button" aria-label={`Remove ${label(id)}`} className="grid size-4 place-items-center rounded text-muted hover:text-fg" onClick={() => onChange(kind, ids.filter((x) => x !== id))}>
                    <X className="size-3" />
                  </button>
                </span>
              ))}
            </>
          )}
        </div>
        {q.isLoading ? (
          <Skeleton rows={1} />
        ) : q.isError ? (
          <FormError>Could not load the list: {errorText(q.error)}. Chosen ones stay.</FormError>
        ) : items.length === 0 ? (
          <p className="text-xs text-faint">None yet; the rule covers ones added later.</p>
        ) : (
          rest.length > 0 && (
            <div className="max-w-xs">
              <Select aria-label={`Add ${scope?.label.toLowerCase() ?? "resources"}`} value="" onChange={(e) => e.target.value && onChange(kind, [...ids, e.target.value])}>
                <option value="">{ids.length ? "Add another…" : "Limit to chosen ones…"}</option>
                {rest.map((i) => (
                  <option key={i.id} value={i.id}>
                    {i.label}
                  </option>
                ))}
              </Select>
            </div>
          )
        )}
      </div>
    </div>
  );
}
