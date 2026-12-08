import { Copy, Globe, Network, Pencil, Plus, RefreshCw, Search, Trash2 } from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";

import { post } from "../api/client";
import { useInstallations, useServers } from "../api/hooks";
import { nodeName } from "../api/types";
import { LocalNamesPanel } from "../components/LocalNamesPanel";
import { errorText, useToast } from "../app/toast";
import { Badge, Button, Empty, IconButton, Input, PageHeader, Panel, Select, Skeleton } from "../components/ui";
import { COPY_BLOCKED, copyText } from "../lib/clipboard";
import { NewZoneDialog } from "../components/dns/NewZoneDialog";
import { RecordDialog } from "../components/dns/RecordDialog";
import { TypedConfirm } from "../components/dns/TypedConfirm";
import { type NodeResult, type Rec, type Zone, EDITABLE, TYPES, relName, ttlText } from "../components/dns/model";

/** Zones and records on PowerDNS nodes (App Store → PowerDNS). */
export function Dns() {
  const toast = useToast();
  const nodes = useServers().data ?? [];
  const installs = useInstallations().data ?? [];
  const dnsNodes = nodes.filter((n) => installs.some((i) => i.server_id === n.id && i.package === "powerdns" && i.status === "installed"));
  const [server, setServer] = useState("");
  const [zones, setZones] = useState<Zone[]>();
  const [zone, setZone] = useState("");
  const [records, setRecords] = useState<Rec[]>();
  const [zq, setZq] = useState("");
  const [q, setQ] = useState("");
  const [typeFilter, setTypeFilter] = useState("all");
  const [editing, setEditing] = useState<Rec | "new">();
  const [addZone, setAddZone] = useState(false);
  const [dropZone, setDropZone] = useState(false);
  const [dropRec, setDropRec] = useState<Rec>();
  const node = server || dnsNodes[0]?.id || "";

  const call = useCallback(
    async <T,>(op: Record<string, unknown>): Promise<T | undefined> => {
      try {
        const r = await post<NodeResult<T>>(`/api/v1/servers/${node}/dns`, op);
        if (r.status !== "succeeded") {
          toast(r.error ?? "DNS operation did not finish", "error");
          return undefined;
        }
        return (r.result ?? true) as T;
      } catch (e) {
        toast(errorText(e), "error");
        return undefined;
      }
    },
    [node, toast],
  );

  const loadZones = useCallback(async () => {
    if (!node) return;
    const z = await call<Zone[]>({ op: "zones" });
    if (z) {
      setZones(z);
      setZone((cur) => (z.some((x) => x.name === cur) ? cur : (z[0]?.name ?? "")));
    }
  }, [node, call]);
  const loadRecords = useCallback(async () => {
    if (!node || !zone) return setRecords([]);
    setRecords(undefined);
    const r = await call<{ records: Rec[] }>({ op: "records", zone });
    setRecords(r?.records ?? []);
  }, [node, zone, call]);

  useEffect(() => void loadZones(), [loadZones]);
  useEffect(() => void loadRecords(), [loadRecords]);

  const shownZones = (zones ?? []).filter((z) => z.name.includes(zq.toLowerCase()));
  const counts = useMemo(() => {
    const c: Record<string, number> = {};
    for (const r of records ?? []) c[r.type] = (c[r.type] ?? 0) + r.contents.length;
    return c;
  }, [records]);
  const rows = useMemo(() => {
    const needle = q.trim().toLowerCase();
    return (records ?? [])
      .filter((r) => typeFilter === "all" || r.type === typeFilter)
      .filter((r) => !needle || r.name.toLowerCase().includes(needle) || r.contents.some((c) => c.toLowerCase().includes(needle)))
      .sort((a, b) => Number(a.name !== zone) - Number(b.name !== zone) || a.name.localeCompare(b.name) || a.type.localeCompare(b.type));
  }, [records, typeFilter, q, zone]);

  const bind = () => (records ?? []).flatMap((r) => r.contents.map((c) => `${r.name}\t${r.ttl}\tIN\t${r.type}\t${c}`)).join("\n");

  if (dnsNodes.length === 0) {
    return (
      <>
        <PageHeader eyebrow="Infrastructure" title="DNS" description="Local names on every node, and authoritative zones on your PowerDNS nodes." />
        <LocalNamesPanel />
        <Panel title="No DNS server yet" className="mt-4">
          <Empty icon={<Network className="size-5" />} title="Install PowerDNS on a node">
            App Store → PowerDNS. Its API key stays on that node; Forge talks to it through the node's helper.
          </Empty>
        </Panel>
      </>
    );
  }

  return (
    <>
      <PageHeader
        eyebrow="Infrastructure"
        title="DNS"
        description="Authoritative zones on your PowerDNS nodes. Ingress endpoints can publish their records here automatically."
        actions={
          <div className="flex items-center gap-2">
            {dnsNodes.length > 1 && (
              <label className="flex items-center gap-2 text-xs text-muted">
                Server
                <Select
                  className="w-auto py-1"
                  value={node}
                  onChange={(e) => {
                    setServer(e.target.value);
                    setZones(undefined);
                    setZone("");
                  }}
                >
                  {dnsNodes.map((n) => (
                    <option key={n.id} value={n.id}>
                      {nodeName(n)}
                    </option>
                  ))}
                </Select>
              </label>
            )}
            <Button variant="primary" onClick={() => setAddZone(true)}>
              <Plus className="size-4" /> New zone
            </Button>
          </div>
        }
      />
      <LocalNamesPanel />
      <div className="mt-4" />

      <div className="grid gap-4 lg:grid-cols-[280px_minmax(0,1fr)]">
        {/* Zones */}
        <Panel
          title={`Zones${zones ? ` (${zones.length})` : ""}`}
          actions={
            <IconButton label="Refresh zones" onClick={() => void loadZones()}>
              <RefreshCw className="size-4" />
            </IconButton>
          }
        >
          <div className="border-b border-line p-2">
            <div className="relative">
              <Search className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-faint" />
              <Input className="py-1 pl-8" value={zq} onChange={(e) => setZq(e.target.value)} placeholder="Filter zones" />
            </div>
          </div>
          {!zones ? (
            <Skeleton rows={3} />
          ) : (
            <ul className="max-h-[60vh] overflow-y-auto p-1.5">
              {shownZones.map((z) => (
                <li key={z.name}>
                  <button
                    className={`flex w-full items-center gap-2.5 rounded-md px-2.5 py-2 text-left ${zone === z.name ? "bg-accent-soft text-accent" : "hover:bg-panel-2"}`}
                    onClick={() => setZone(z.name)}
                  >
                    <Globe className="size-4 shrink-0 opacity-70" />
                    <span className="min-w-0 flex-1">
                      <span className="block truncate text-[13px] font-medium">{z.name.replace(/\.$/, "")}</span>
                      <span className="block text-[11px] text-faint">serial {z.serial}</span>
                    </span>
                  </button>
                </li>
              ))}
              {shownZones.length === 0 && (
                <li className="px-3 py-6 text-center text-[13px] text-muted">
                  {zones.length === 0 ? (
                    <>
                      No zones yet.{" "}
                      <button className="text-accent hover:underline" onClick={() => setAddZone(true)}>
                        Create one
                      </button>
                    </>
                  ) : (
                    "No match."
                  )}
                </li>
              )}
            </ul>
          )}
        </Panel>

        {/* Records */}
        <Panel
          title={zone ? zone.replace(/\.$/, "") : "Records"}
          description={zone ? `${(records ?? []).reduce((n, r) => n + r.contents.length, 0)} records` : undefined}
          actions={
            zone && (
              <div className="flex items-center gap-1">
                <IconButton
                  label="Copy as zone file"
                  onClick={() => {
                    void copyText(bind()).then((ok) => (ok ? toast("Zone copied in BIND format") : toast(COPY_BLOCKED, "error")));
                  }}
                >
                  <Copy className="size-4" />
                </IconButton>
                <IconButton label="Refresh records" onClick={() => void loadRecords()}>
                  <RefreshCw className="size-4" />
                </IconButton>
                <IconButton label="Delete zone" className="hover:text-bad" onClick={() => setDropZone(true)}>
                  <Trash2 className="size-4" />
                </IconButton>
                <Button variant="primary" onClick={() => setEditing("new")}>
                  <Plus className="size-4" /> Record
                </Button>
              </div>
            )
          }
        >
          {!zone ? (
            <Empty icon={<Globe className="size-5" />} title="Pick or create a zone" />
          ) : (
            <>
              <div className="flex flex-wrap items-center gap-2 border-b border-line px-4 py-2.5">
                <div className="flex flex-wrap gap-1">
                  {["all", ...Object.keys(counts).sort()].map((t) => (
                    <button
                      key={t}
                      onClick={() => setTypeFilter(t)}
                      className={`rounded-full border px-2.5 py-0.5 text-xs ${typeFilter === t ? "border-accent/40 bg-accent-soft text-accent" : "border-line text-muted hover:text-fg"}`}
                    >
                      {t === "all" ? "All" : t}
                      <span className="ml-1 text-faint">{t === "all" ? Object.values(counts).reduce((a, b) => a + b, 0) : counts[t]}</span>
                    </button>
                  ))}
                </div>
                <div className="relative ml-auto w-full sm:w-56">
                  <Search className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-faint" />
                  <Input className="py-1 pl-8" value={q} onChange={(e) => setQ(e.target.value)} placeholder="Search name or value" />
                </div>
              </div>
              {!records ? (
                <Skeleton rows={5} />
              ) : rows.length === 0 ? (
                <Empty icon={<Network className="size-5" />} title={records.length ? "No matching records" : "No records"}>
                  {!records.length && "Add an A record to point a name at a server."}
                </Empty>
              ) : (
                <div className="overflow-x-auto">
                  <table className="w-full text-[13px]">
                    <thead>
                      <tr className="border-b border-line text-left text-[11px] tracking-wide text-faint uppercase">
                        <th className="px-4 py-2 font-medium">Name</th>
                        <th className="px-2 py-2 font-medium">Type</th>
                        <th className="px-2 py-2 font-medium">Value</th>
                        <th className="px-2 py-2 font-medium">TTL</th>
                        <th />
                      </tr>
                    </thead>
                    <tbody className="divide-y divide-line">
                      {rows.map((r) => {
                        const locked = !EDITABLE.includes(r.type) || (r.type === "NS" && r.name === zone);
                        return (
                          <tr key={`${r.name}/${r.type}`} className="group align-top hover:bg-panel-2/60">
                            <td className="px-4 py-2.5">
                              <span className="font-mono text-xs font-medium">{relName(r.name, zone)}</span>
                              {r.name !== zone && <div className="truncate font-mono text-[11px] text-faint">{r.name}</div>}
                            </td>
                            <td className="px-2 py-2.5">
                              <span className={`font-mono text-xs font-semibold ${TYPES[r.type]?.tone ?? "text-faint"}`}>{r.type}</span>
                            </td>
                            <td className="max-w-[420px] px-2 py-2.5">
                              <div className="flex flex-col gap-1">
                                {r.contents.map((c) => (
                                  <span key={c} className="w-fit max-w-full truncate rounded bg-panel-2 px-1.5 py-0.5 font-mono text-xs" title={c}>
                                    {c}
                                  </span>
                                ))}
                              </div>
                            </td>
                            <td className="px-2 py-2.5 text-xs text-muted tabular-nums">{ttlText(r.ttl)}</td>
                            <td className="px-3 py-2 text-right whitespace-nowrap">
                              {locked ? (
                                <Badge>managed</Badge>
                              ) : (
                                <span className="opacity-60 group-hover:opacity-100">
                                  <IconButton label="Edit" onClick={() => setEditing(r)}>
                                    <Pencil className="size-4" />
                                  </IconButton>
                                  <IconButton label="Delete" className="hover:text-bad" onClick={() => setDropRec(r)}>
                                    <Trash2 className="size-4" />
                                  </IconButton>
                                </span>
                              )}
                            </td>
                          </tr>
                        );
                      })}
                    </tbody>
                  </table>
                </div>
              )}
            </>
          )}
        </Panel>
      </div>

      <RecordDialog
        zone={zone}
        rec={editing}
        existing={records ?? []}
        onClose={() => setEditing(undefined)}
        onSave={async (r, replaced) => {
          if (replaced && (replaced.name !== r.name || replaced.type !== r.type)) {
            if (!(await call({ op: "delete_records", zone, name: replaced.name, rtype: replaced.type }))) return false;
          }
          const ok = await call({ op: "set_records", zone, name: r.name, rtype: r.type, ttl: r.ttl, contents: r.contents });
          if (ok) {
            toast(`${r.type} ${relName(r.name, zone)} saved`);
            void loadRecords();
            void loadZones();
          }
          return !!ok;
        }}
      />

      <NewZoneDialog
        open={addZone}
        onOpenChange={setAddZone}
        onCreate={async (name, ns) => {
          const ok = await call({ op: "create_zone", zone: name, nameservers: ns });
          if (ok) {
            toast(`Zone ${name} created`);
            setZone(name);
            void loadZones();
          }
          return !!ok;
        }}
      />

      <TypedConfirm
        open={dropZone}
        onOpenChange={setDropZone}
        title={`Delete zone ${zone.replace(/\.$/, "")}?`}
        word={zone.replace(/\.$/, "")}
        body="Every record in the zone is removed and the domain stops resolving from this server."
        onConfirm={async () => {
          if (await call({ op: "delete_zone", zone })) {
            toast(`Zone ${zone} deleted`);
            setZone("");
            void loadZones();
            return true;
          }
          return false;
        }}
      />

      <TypedConfirm
        open={!!dropRec}
        onOpenChange={(o) => !o && setDropRec(undefined)}
        title={dropRec ? `Delete ${dropRec.type} ${relName(dropRec.name, zone)}?` : ""}
        body={dropRec ? `${dropRec.contents.length} value${dropRec.contents.length === 1 ? "" : "s"}: ${dropRec.contents.join(", ")}` : ""}
        onConfirm={async () => {
          if (dropRec && (await call({ op: "delete_records", zone, name: dropRec.name, rtype: dropRec.type }))) {
            toast("Record deleted");
            void loadRecords();
            return true;
          }
          return false;
        }}
      />
    </>
  );
}
