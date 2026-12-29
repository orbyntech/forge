import { Link, useNavigate, useSearch } from "@tanstack/react-router";
import { ArrowRight, BellRing, CheckCircle2, ExternalLink, Eye, RefreshCw, ShieldCheck, Zap } from "lucide-react";

import { useInstallations, useServers } from "../api/hooks";
import { useCheckUpdates, usePackageUpdates, useUpdatePolicy } from "../api/packageUpdates";
import type { UpdateRow } from "../api/types";
import { errorText, useToast } from "../app/toast";
import { UpdateKindBadge } from "../components/updates/PackageUpdateBadge";
import { usePackageUpdateMenu } from "../components/updates/usePackageUpdateMenu";
import { Badge, Button, Empty, ErrorNote, Mono, RowMenu, Select, Skeleton, Table, Td, ago, time, useRowMenu } from "../components/ui";
import { useCrumbs } from "../app/crumbs";
import { Card, PageHead } from "../components/ui/forge";
import { FilterBar } from "../components/filters/FilterBar";
import type { UpdatesSearch } from "../app/router";
import { pendingUpdates, UPDATE_KIND, UPDATE_KINDS } from "../lib/packageUpdates";
import { csv, one, toCsv } from "../lib/search";
import { shortId } from "../lib/shortId";

/** `true`/`false` or a date: is the line past end of life, or how many days are left. */
function eolInfo(eol: string | null): { past: boolean; days?: number } | null {
  if (!eol) return null;
  if (eol === "true") return { past: true };
  if (eol === "false") return null;
  const t = Date.parse(eol);
  if (Number.isNaN(t)) return null;
  const days = Math.ceil((t - Date.now()) / 86_400_000);
  return { past: days <= 0, days };
}

function Lifecycle({ r }: { r: UpdateRow }) {
  const u = r.upstream;
  if (!u) return <span className="text-xs text-faint">—</span>;
  const eol = eolInfo(u.eol);
  return (
    <div className="flex flex-wrap items-center gap-1">
      <Badge tone="muted">line {u.line}</Badge>
      {u.lts && <Badge tone="ok">LTS</Badge>}
      {!u.newest_line && <Badge tone="accent">latest</Badge>}
      {eol?.past ? <Badge tone="bad">EOL</Badge> : eol?.days !== undefined && eol.days < 180 ? <Badge tone="warn">EOL in {eol.days} d</Badge> : null}
      {u.newest_line && <span className="text-2xs text-faint">newest line {u.newest_line}</span>}
    </div>
  );
}

/** Installed packages from package repositories, and the updates their nodes offer. */
export function Updates() {
  useCrumbs([{ label: "Applications", to: "/apps" }, { label: "Package updates" }]);
  const rows = usePackageUpdates();
  const nodes = useServers().data ?? [];
  const installations = useInstallations().data ?? [];
  const check = useCheckUpdates();
  const menu = usePackageUpdateMenu();
  const rm = useRowMenu();
  const policy = useUpdatePolicy();
  const toast = useToast();
  const search = useSearch({ from: "/apps-updates" });
  const navigate = useNavigate();
  const patch = (p: Partial<UpdatesSearch>) => void navigate({ from: "/apps-updates", to: "/apps-updates", search: (s) => ({ ...s, ...p }), replace: true });
  const q = search.q ?? "";
  const show = search.show ?? "updates";
  const kinds = csv(search.kind);

  const host = (id: string) => nodes.find((n) => n.id === id)?.hostname ?? shortId(id);
  const all = rows.data ?? [];
  const pending = pendingUpdates(all);
  const base = all.filter(
    (r) => (!search.node || r.server_id === search.node) && (!kinds.length || (!!r.kind && kinds.includes(r.kind))) && `${r.name} ${r.package} ${host(r.server_id)}`.toLowerCase().includes(q.toLowerCase()),
  );
  const offered = base.filter((r) => r.kind);
  // Skipped and postponed updates stay in sight, after the others.
  const list = [...pendingUpdates(base), ...offered.filter((r) => r.quiet), ...(show === "all" ? base.filter((r) => !r.kind) : [])];
  const nodeIds = [...new Set(all.map((r) => r.server_id))].sort((a, b) => host(a).localeCompare(host(b)));
  const lastCheck = Math.max(0, ...all.map((r) => r.checked_at ?? 0));

  const runCheck = () =>
    check.mutate(undefined, {
      onSuccess: (r) => toast(r.checks ? `Checking ${r.checks} installation${r.checks === 1 ? "" : "s"} for updates` : "Nothing to check"),
      onError: (e) => toast(errorText(e), "error"),
    });

  return (
    <>
      <PageHead
        title="Package updates"
        sub="Updates for packages installed on your nodes, from each node's own package repositories and the registries of container packages. Vendor release lines show which versions are LTS, latest or near end of life. Forge and its agents update under Administration → Forge updates."
        actions={
          <Button onClick={runCheck} disabled={check.isPending}>
            <RefreshCw className={`size-4 ${check.isPending ? "animate-spin" : ""}`} /> Check now
          </Button>
        }
      />
      <div className="mb-4 grid gap-3 sm:grid-cols-3">
        <Summary icon={<BellRing className="size-4" />} label="Updates available" value={pending.length} tone={pending.length ? "warn" : "ok"} />
        <Summary icon={<ShieldCheck className="size-4" />} label="Patch and security" value={pending.filter((r) => r.kind === "patch" || r.kind === "revision").length} />
        <Summary icon={<RefreshCw className="size-4" />} label="Last checked" value={lastCheck ? ago(lastCheck) : "never"} />
      </div>
      <FilterBar
        status={{
          label: "Show",
          value: show,
          onChange: (v) => patch({ show: v === "all" ? "all" : undefined }),
          options: [
            { id: "updates", label: "With updates", count: offered.length },
            { id: "all", label: "All tracked", count: base.length },
          ],
        }}
        search={{ value: q, onChange: (v) => patch({ q: v || undefined }), placeholder: "Search packages or nodes" }}
        filters={[
          {
            id: "kind",
            label: "Kind",
            multi: true,
            value: kinds,
            onChange: (v) => patch({ kind: toCsv(v) }),
            options: UPDATE_KINDS.map((k) => ({ value: k, label: UPDATE_KIND[k].label, count: pending.filter((r) => r.kind === k).length })),
          },
          { id: "node", label: "Node", value: one(search.node), onChange: (v) => patch({ node: v[0] }), options: nodeIds.map((id) => ({ value: id, label: host(id) })) },
        ]}
        onClear={() => patch({ q: undefined, kind: undefined, node: undefined })}
      />
      <Card flush title={show === "updates" ? `${list.length} update${list.length === 1 ? "" : "s"}` : `${list.length} package${list.length === 1 ? "" : "s"}`}>
        <ErrorNote error={rows.error} />
        {rows.isLoading ? (
          <Skeleton />
        ) : list.length === 0 ? (
          <Empty icon={<CheckCircle2 className="size-5" />} title={all.length ? (show === "updates" ? "Everything is up to date" : "Nothing matches") : "No tracked packages"}>
            {all.length
              ? lastCheck
                ? `Last checked ${ago(lastCheck)}. Forge checks every six hours.`
                : "Run a check to ask your nodes what their repositories offer."
              : "Packages installed from the App Store appear here."}
          </Empty>
        ) : (
          <Table head={["Package", "Node", "Installed", "", "Available", "Release line", "Policy", ""]}>
            {list.map((r) => {
              const busy = r.status.endsWith("ing");
              const actions = menu.actions(r);
              const failure = installations.find((i) => i.id === r.installation_id)?.last_error;
              return (
                <tr key={r.installation_id} className={`hover:bg-panel-2/60 ${r.quiet ? "text-muted" : ""}`} {...rm.rowProps(actions, `Actions for ${r.name}`)}>
                  <Td>
                    <div className="font-medium">{r.name}</div>
                    <div className="text-2xs text-faint">
                      {r.manager || "—"} · <Mono>{r.os_package || r.package}</Mono>
                    </div>
                    {failure && (
                      <div className="mt-0.5 line-clamp-2 max-w-xs text-2xs break-words text-bad" title={failure}>
                        Last job failed: {failure}
                      </div>
                    )}
                  </Td>
                  <Td>
                    <Link to="/nodes/$nodeId" params={{ nodeId: r.server_id }} className="hover:text-accent">
                      {host(r.server_id)}
                    </Link>
                  </Td>
                  <Td>
                    <Mono>{r.installed || "unknown"}</Mono>
                    {r.running && <div className="text-2xs text-faint">running {r.running}</div>}
                    {r.held && (
                      <div className="text-2xs text-faint" title="Operating system updates outside Forge do not move it">
                        held in place
                      </div>
                    )}
                  </Td>
                  <Td className="px-0!">{r.kind && <ArrowRight className="size-3.5 text-faint" />}</Td>
                  <Td>
                    {r.kind ? (
                      <div className="space-y-0.5">
                        <Mono>{r.candidate}</Mono>
                        <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5">
                          {r.quiet ? (
                            <span className="text-2xs text-faint" title={r.snoozed_until ? time(r.snoozed_until) : undefined}>
                              {r.skipped === r.candidate ? "skipped" : r.snoozed_until ? `reminder ${ago(r.snoozed_until)}` : "not shown"}
                            </span>
                          ) : (
                            <UpdateKindBadge r={r} />
                          )}
                          {r.release_notes && (
                            <a href={r.release_notes} target="_blank" rel="noreferrer" title="Release notes" className="inline-flex items-center gap-1 text-xs text-muted hover:text-accent">
                              Notes <ExternalLink className="size-3.5" aria-hidden />
                            </a>
                          )}
                        </div>
                      </div>
                    ) : (
                      <span className="text-xs text-ok">up to date</span>
                    )}
                    {r.upstream?.ahead_of_node && (
                      <div className="mt-0.5 text-2xs text-warn" title="The vendor has released a newer build that this node's repositories do not offer yet.">
                        {r.upstream.latest} released upstream · not on this node yet
                      </div>
                    )}
                  </Td>
                  <Td>
                    <Lifecycle r={r} />
                  </Td>
                  <Td className="px-2!">
                    <Select
                      className="h-7 w-auto py-0 text-xs"
                      value={r.update_policy}
                      aria-label="Update policy"
                      onChange={(e) =>
                        policy.mutate(
                          { id: r.installation_id, update_policy: e.target.value as "notify" | "auto_patch" },
                          { onSuccess: () => toast("Update policy saved"), onError: (er) => toast(errorText(er), "error") },
                        )
                      }
                    >
                      <option value="notify" data-hint="Shows updates; you decide when each one is installed.">
                        Notify me
                      </option>
                      <option value="auto_patch" data-hint="Installs patch, security and packaging updates by itself. Never applies minor or major versions.">
                        Auto-apply patches
                      </option>
                    </Select>
                    {r.update_policy === "auto_patch" && <div className="mt-0.5 text-2xs text-faint whitespace-nowrap">never minor or major versions</div>}
                  </Td>
                  <Td className="pl-0! text-right whitespace-nowrap">
                    {r.quiet ? (
                      <Button className="h-7 px-2.5 text-xs" onClick={() => menu.showAgain(r)}>
                        <Eye className="size-3.5" /> Show again
                      </Button>
                    ) : (
                      r.kind && (
                        <Button variant="primary" className="h-7 px-2.5 text-xs" disabled={busy} onClick={() => menu.review(r)}>
                          <Zap className="size-3.5" /> {busy ? r.status : "Update"}
                        </Button>
                      )
                    )}
                    <RowMenu actions={actions} label={`Actions for ${r.name}`} />
                  </Td>
                </tr>
              );
            })}
          </Table>
        )}
      </Card>

      {rm.menu}
      {menu.dialogs}
    </>
  );
}

function Summary({ icon, label, value, tone }: { icon: React.ReactNode; label: string; value: React.ReactNode; tone?: "ok" | "warn" }) {
  return (
    <div className="flex items-center gap-3 rounded-lg border border-line bg-panel px-3 py-2.5">
      <span className={`grid size-8 place-items-center rounded-md ${tone === "warn" ? "bg-warn-soft text-warn" : tone === "ok" ? "bg-ok-soft text-ok" : "bg-accent-soft text-accent"}`}>{icon}</span>
      <div>
        <div className="text-2xs text-faint">{label}</div>
        <div className="text-sm font-semibold tabular-nums">{value}</div>
      </div>
    </div>
  );
}
