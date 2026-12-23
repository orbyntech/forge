import { useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { Copy, Globe, Network, Pencil, Plus, RefreshCw, Search, Server, Trash2 } from "lucide-react";
import { useMemo, useState } from "react";

import { type Rec, dnsKeys, dnsOp, useDnsRecords, useDnsZones } from "../api/dns";
import { useInstallations, useServers } from "../api/hooks";
import { nodeName } from "../api/types";
import { useCrumbs } from "../app/crumbs";
import { errorText, useToast } from "../app/toast";
import { NewZoneDialog } from "../components/dns/NewZoneDialog";
import { RecordDialog } from "../components/dns/RecordDialog";
import { EDITABLE, TYPES, relName, ttlText } from "../components/dns/model";
import { LocalNamesPanel } from "../components/LocalNamesPanel";
import { CopyIcon, ErrorNote, Select, Skeleton, TypedConfirm } from "../components/ui";
import { type Column, DataTable } from "../components/ui/datatable";
import { FEmpty, PageHead } from "../components/ui/forge";
import { COPY_BLOCKED, copyText } from "../lib/clipboard";

const bare = (z: string) => z.replace(/\.$/, "");

/** Zones and records on PowerDNS nodes (App Store → PowerDNS), plus the local names every node resolves. */
export function Dns() {
  useCrumbs([{ label: "DNS" }]);
  const toast = useToast();
  const nodes = useServers().data ?? [];
  const installs = useInstallations().data ?? [];
  const dnsNodes = nodes.filter((n) => installs.some((i) => i.server_id === n.id && i.package === "powerdns" && i.status === "installed"));
  const [ui, setUi] = useState<{ server: string; zone: string; zq: string; editing?: Rec | "new"; addZone: boolean; dropZone: boolean; dropRec?: Rec }>({ server: "", zone: "", zq: "", addZone: false, dropZone: false });
  const patch = (p: Partial<typeof ui>) => setUi((u) => ({ ...u, ...p }));
  const node = dnsNodes.some((n) => n.id === ui.server) ? ui.server : (dnsNodes[0]?.id ?? "");

  const qc = useQueryClient();
  const zonesQ = useDnsZones(node);
  const zones = Array.isArray(zonesQ.data) ? zonesQ.data : undefined;
  // The chosen zone while it exists, else the first one.
  const zone = zones?.some((z) => z.name === ui.zone) ? ui.zone : (zones?.[0]?.name ?? "");
  const recordsQ = useDnsRecords(node, zone);
  const records = useMemo(() => (zone && Array.isArray(recordsQ.data) ? recordsQ.data : undefined), [zone, recordsQ.data]);
  const loadZones = () => qc.invalidateQueries({ queryKey: dnsKeys.zones(node) });
  const loadRecords = () => qc.invalidateQueries({ queryKey: dnsKeys.records(node, zone) });
  const shownZones = (zones ?? []).filter((z) => z.name.includes(ui.zq.trim().toLowerCase()));
  const valueCount = (records ?? []).reduce((n, r) => n + (r.contents?.length ?? 0), 0);

  /** A change on the node; a failure is a toast and `undefined`. */
  const call = async <T,>(op: Record<string, unknown>): Promise<T | undefined> => {
    try {
      return await dnsOp<T>(node, op);
    } catch (e) {
      toast(errorText(e), "error");

      return undefined;
    }
  };

  const bind = () => (records ?? []).flatMap((r) => (r.contents ?? []).map((c) => `${r.name}\t${r.ttl}\tIN\t${r.type}\t${c}`)).join("\n");

  const cols: Column<Rec>[] = [
    {
      id: "name",
      header: "Name",
      sort: (r) => `${r.name === zone ? 0 : 1}${r.name}`,
      cell: (r) => (
        <span className="col" style={{ gap: 0, minWidth: 0 }}>
          <span className="mono nm">{relName(r.name, zone)}</span>
          {r.name !== zone && (
            <span className="mono xs faint trunc" title={r.name}>
              {r.name}
            </span>
          )}
        </span>
      ),
    },
    { id: "type", header: "Type", sort: (r) => r.type, cell: (r) => <span className={`mono sm ${TYPES[r.type]?.tone ?? "faint"}`} style={{ fontWeight: 650 }}>{r.type}</span> },
    {
      id: "value",
      header: "Value",
      cell: (r) => (
        <span className="col" style={{ gap: 3, minWidth: 0 }}>
          {(r.contents ?? []).map((c) => (
            <span key={c} className="row" style={{ gap: 4, minWidth: 0 }}>
              <span className="mono sm trunc" style={{ maxWidth: 420 }} title={c}>
                {c}
              </span>
              <CopyIcon text={c} label={`Copy ${r.type} value`} />
            </span>
          ))}
        </span>
      ),
    },
    { id: "ttl", header: "TTL", sort: (r) => r.ttl, cell: (r) => <span className="mono xs muted">{ttlText(r.ttl)}</span> },
    {
      id: "act",
      header: "",
      right: true,
      cell: (r) => {
        const locked = !EDITABLE.includes(r.type) || (r.type === "NS" && r.name === zone);

        return locked ? (
          <span className="badge b-line" title={r.type === "NS" ? "The apex name servers belong to the zone" : "Forge edits only the common record types"}>
            managed
          </span>
        ) : (
          <span className="row" style={{ gap: 2, justifyContent: "flex-end" }}>
            <button type="button" className="btn sm ghost" aria-label={`Edit ${r.type} ${relName(r.name, zone)}`} onClick={() => patch({ editing: r })}>
              <Pencil className="i" />
            </button>
            <button type="button" className="btn sm ghost" aria-label={`Delete ${r.type} ${relName(r.name, zone)}`} onClick={() => patch({ dropRec: r })}>
              <Trash2 className="i" />
            </button>
          </span>
        );
      },
    },
  ];

  const head = (
    <PageHead
      title="DNS"
      sub="Local names on every node, and authoritative zones on your PowerDNS nodes. Ingress routes can publish their records here automatically."
      info={
        <>
          <p>
            <b>Local names</b> resolve on every node of the fleet (service and node names inside the cluster network).
          </p>
          <p>
            <b>Zones</b> live on a PowerDNS node. Its API key stays on that node; Forge talks to it through the node&apos;s helper.
          </p>
        </>
      }
      actions={
        dnsNodes.length > 0 && (
          <>
            {dnsNodes.length > 1 && (
              <div style={{ width: 200 }}>
                <Select aria-label="DNS server" value={node} onChange={(e) => patch({ server: e.target.value, zone: "" })}>
                  {dnsNodes.map((n) => (
                    <option key={n.id} value={n.id}>
                      {nodeName(n)}
                    </option>
                  ))}
                </Select>
              </div>
            )}
            <button type="button" className="btn pri" onClick={() => patch({ addZone: true })}>
              <Plus className="i" />
              Zone
            </button>
          </>
        )
      }
    />
  );

  if (dnsNodes.length === 0) {
    return (
      <>
        {head}
        <div className="card mb">
          <FEmpty
            icon={<Network className="i" />}
            title="No DNS server yet"
            action={
              <Link to="/app-store/$packageId" params={{ packageId: "powerdns" }} className="btn pri">
                Install PowerDNS
              </Link>
            }
          >
            Install PowerDNS on a node to host authoritative zones. Its API key stays on that node.
          </FEmpty>
        </div>
        <LocalNamesPanel />
      </>
    );
  }

  const serverNode = dnsNodes.find((n) => n.id === node);

  return (
    <>
      {head}

      <div className="ing mb">
        <aside className="ing-list">
          <div className="card ingl">
            <div className="ingl-h">
              <b>Zones</b>
              <span className="badge">{zones?.length ?? "—"}</span>
              <span className="grow" />
              <button type="button" className="btn sm ghost" aria-label="Refresh zones" title="Refresh zones" onClick={() => void loadZones()}>
                <RefreshCw className={`i ${zonesQ.isFetching ? "animate-spin" : ""}`} />
              </button>
            </div>
            <div className="fsearch" style={{ margin: "0 6px 6px" }}>
              <Search className="i" />
              <input value={ui.zq} onChange={(e) => patch({ zq: e.target.value })} placeholder="Filter zones" aria-label="Filter zones" data-bare />
            </div>
            {zonesQ.isError ? (
              <ErrorNote error={zonesQ.error} />
            ) : !zones ? (
              <Skeleton rows={3} />
            ) : shownZones.length === 0 ? (
              <div className="sm muted" style={{ padding: "16px 10px", textAlign: "center" }}>
                {zones.length === 0 ? (
                  <>
                    No zones yet.{" "}
                    <button type="button" className="linkbtn" onClick={() => patch({ addZone: true })}>
                      Create one
                    </button>
                  </>
                ) : (
                  "No zone matches."
                )}
              </div>
            ) : (
              shownZones.map((z) => (
                <button key={z.name} type="button" className={`ingi ${z.name === zone ? "on" : ""}`} aria-current={z.name === zone ? "true" : undefined} onClick={() => patch({ zone: z.name })}>
                  <span className="ingi-t" style={{ ["--c" as string]: "var(--color-accent)" }}>
                    <Globe style={{ width: 15, height: 15 }} />
                  </span>
                  <span className="ingi-m">
                    <span className="ingi-n">
                      <b className="trunc" title={bare(z.name)}>{bare(z.name)}</b>
                    </span>
                    <span className="ingi-s mono">serial {z.serial}</span>
                  </span>
                </button>
              ))
            )}
          </div>
        </aside>

        <section className="ing-main">
          {!zone ? (
            <div className="card">
              <FEmpty
                icon={<Globe className="i" />}
                title={zonesQ.isLoading ? "Loading zones…" : "Pick or create a zone"}
                action={
                  <button type="button" className="btn" onClick={() => patch({ addZone: true })}>
                    <Plus className="i" />
                    New zone
                  </button>
                }
              />
            </div>
          ) : (
            <>
              <div className="card ing-head">
                <div className="row wrap">
                  <Globe className="i" />
                  <b className="mono trunc" style={{ fontSize: 15, minWidth: 0 }} title={bare(zone)}>
                    {bare(zone)}
                  </b>
                  <span className="badge b-line">{records ? `${valueCount} record${valueCount === 1 ? "" : "s"}` : "—"}</span>
                  <span className="grow" />
                  <button
                    type="button"
                    className="btn sm"
                    disabled={!records?.length}
                    onClick={() => void copyText(bind()).then((ok) => (ok ? toast("Zone copied in BIND format") : toast(COPY_BLOCKED, "error")))}
                  >
                    <Copy className="i" />
                    Copy zone file
                  </button>
                  <button type="button" className="btn sm" aria-label="Refresh records" title="Refresh records" onClick={() => void loadRecords()}>
                    <RefreshCw className={`i ${recordsQ.isFetching ? "animate-spin" : ""}`} />
                  </button>
                  <button type="button" className="btn sm danger" onClick={() => patch({ dropZone: true })}>
                    <Trash2 className="i" />
                    Delete zone
                  </button>
                </div>
                {serverNode && (
                  <div className="ing-facts">
                    <span>
                      <Server />
                      served by <Link to="/nodes/$nodeId" params={{ nodeId: serverNode.id }}>{nodeName(serverNode)}</Link>
                    </span>
                  </div>
                )}
              </div>
              <DataTable
                key={zone}
                rows={records}
                rowKey={(r) => `${r.name}/${r.type}`}
                columns={cols}
                noun="record sets"
                placeholder="Search name or value…"
                text={(r) => `${r.name} ${r.type} ${(r.contents ?? []).join(" ")}`}
                quick={{ get: (r) => r.type }}
                loading={recordsQ.isLoading}
                error={recordsQ.isError ? recordsQ.error : undefined}
                sort="name"
                storageKey="forge.dns.records"
                onRow={(r) => (EDITABLE.includes(r.type) && !(r.type === "NS" && r.name === zone) ? patch({ editing: r }) : undefined)}
                actions={
                  <button type="button" className="btn sm pri" onClick={() => patch({ editing: "new" })}>
                    <Plus className="i" />
                    <span>Record</span>
                  </button>
                }
                empty={
                  <FEmpty
                    icon={<Network className="i" />}
                    title="No records"
                    action={
                      <button type="button" className="btn pri" onClick={() => patch({ editing: "new" })}>
                        <Plus className="i" />
                        Add a record
                      </button>
                    }
                  >
                    Add an A record to point a name at a server.
                  </FEmpty>
                }
              />
            </>
          )}
        </section>
      </div>

      <LocalNamesPanel />

      <RecordDialog
        zone={zone}
        rec={ui.editing}
        existing={records ?? []}
        onClose={() => patch({ editing: undefined })}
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
        open={ui.addZone}
        onOpenChange={(o) => patch({ addZone: o })}
        onCreate={async (name, ns) => {
          const ok = await call({ op: "create_zone", zone: name, nameservers: ns });

          if (ok) {
            toast(`Zone ${name} created`);
            patch({ zone: name });
            void loadZones();
          }

          return !!ok;
        }}
      />

      <TypedConfirm
        open={ui.dropZone}
        onOpenChange={(o) => patch({ dropZone: o })}
        title={`Delete zone ${bare(zone)}?`}
        word={bare(zone)}
        wordLabel="Type the zone name to confirm"
        body={`Every record in the zone (${valueCount}) is removed and the domain stops resolving from ${serverNode ? nodeName(serverNode) : "this server"}. Ingress routes that publish records here stop updating them.`}
        onConfirm={async () => {
          if (await call({ op: "delete_zone", zone })) {
            toast(`Zone ${bare(zone)} deleted`);
            patch({ zone: "" });
            void loadZones();

            return true;
          }

          return false;
        }}
      />

      <TypedConfirm
        open={!!ui.dropRec}
        onOpenChange={(o) => !o && patch({ dropRec: undefined })}
        title={ui.dropRec ? `Delete ${ui.dropRec.type} ${relName(ui.dropRec.name, zone)}?` : ""}
        body={ui.dropRec ? `${ui.dropRec.contents.length} value${ui.dropRec.contents.length === 1 ? "" : "s"}: ${ui.dropRec.contents.join(", ")}` : ""}
        onConfirm={async () => {
          const rec = ui.dropRec;

          if (rec && (await call({ op: "delete_records", zone, name: rec.name, rtype: rec.type }))) {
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
