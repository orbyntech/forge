import { Copy, Globe, Network, Plus, RefreshCw, Trash2 } from "lucide-react";
import { useQueryClient } from "@tanstack/react-query";
import { useMemo, useState } from "react";

import { type Rec, dnsKeys, dnsOp, useDnsRecords, useDnsZones } from "../api/dns";
import { useInstallations, useServers } from "../api/hooks";
import { nodeName } from "../api/types";
import { LocalNamesPanel } from "../components/LocalNamesPanel";
import { errorText, useToast } from "../app/toast";
import { Button, Empty, IconButton, PageHeader, Panel, Select, TypedConfirm } from "../components/ui";
import { COPY_BLOCKED, copyText } from "../lib/clipboard";
import { NewZoneDialog } from "../components/dns/NewZoneDialog";
import { RecordDialog } from "../components/dns/RecordDialog";
import { relName } from "../components/dns/model";
import { RecordsBody } from "../components/dns/RecordsBody";
import { ZoneList } from "../components/dns/ZoneList";

/** Zones and records on PowerDNS nodes (App Store → PowerDNS). */
export function Dns() {
  const toast = useToast();
  const nodes = useServers().data ?? [];
  const installs = useInstallations().data ?? [];
  const dnsNodes = nodes.filter((n) => installs.some((i) => i.server_id === n.id && i.package === "powerdns" && i.status === "installed"));
  const [server, setServer] = useState("");
  const [picked, setZone] = useState("");
  const [zq, setZq] = useState("");
  const [q, setQ] = useState("");
  const [typeFilter, setTypeFilter] = useState("all");
  const [editing, setEditing] = useState<Rec | "new">();
  const [addZone, setAddZone] = useState(false);
  const [dropZone, setDropZone] = useState(false);
  const [dropRec, setDropRec] = useState<Rec>();
  const node = server || dnsNodes[0]?.id || "";

  const qc = useQueryClient();
  const zonesQ = useDnsZones(node);
  const zones = zonesQ.data;
  // The chosen zone while it exists, else the first one.
  const zone = zones?.some((z) => z.name === picked) ? picked : (zones?.[0]?.name ?? "");
  const recordsQ = useDnsRecords(node, zone);
  const records = useMemo(() => (zone ? recordsQ.data : []), [zone, recordsQ.data]);
  const loadZones = () => qc.invalidateQueries({ queryKey: dnsKeys.zones(node) });
  const loadRecords = () => qc.invalidateQueries({ queryKey: dnsKeys.records(node, zone) });

  /** A change on the node; a failure is a toast and `undefined`. */
  const call = async <T,>(op: Record<string, unknown>): Promise<T | undefined> => {
    try {
      return await dnsOp<T>(node, op);
    } catch (e) {
      toast(errorText(e), "error");
      return undefined;
    }
  };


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
        <ZoneList zones={zones} error={zonesQ.isError ? zonesQ.error : null} zone={zone} filter={zq} onFilter={setZq} onPick={setZone} onRefresh={() => void loadZones()} onAdd={() => setAddZone(true)} />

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
              <RecordsBody
                zone={zone}
                records={records}
                error={recordsQ.isError ? recordsQ.error : null}
                q={q}
                onQ={setQ}
                typeFilter={typeFilter}
                onTypeFilter={setTypeFilter}
                onEdit={setEditing}
                onDelete={setDropRec}
              />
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
        wordLabel="Type the zone name to confirm"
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
