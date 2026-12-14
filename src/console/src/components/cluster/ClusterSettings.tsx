// Cluster › Settings: name, description, badge, region, environment, tags,
// the (fleet-wide) agent update window, and Delete (unavailable while
// environments target the cluster).
import { Link, useNavigate } from "@tanstack/react-router";
import { Download, Loader2, Settings, Trash2, TriangleAlert } from "lucide-react";
import { useState } from "react";

import { useAutoUpdate } from "../../api/agentUpdates";
import { useAllEnvironments, useDeleteCluster, useSaveCluster } from "../../api/hooks";
import { useSetClusterRegion } from "../../api/infra";
import type { Cluster } from "../../api/types";
import { errorText, useToast } from "../../app/toast";
import { ClusterBadge, imageToDataUrl, initials } from "../ClusterBadge";
import { EnvLink } from "../infra/parts";
import { TagEditor } from "../TagEditor";
import { Confirm, ErrorNote, Input, Select, Skeleton, TextArea } from "../ui";
import { Card, Pill } from "../ui/forge";

/** The Settings tab of one cluster. */
export function ClusterSettings({ cluster }: { cluster: Cluster }) {
  const envs = useAllEnvironments().data ?? [];
  const save = useSaveCluster();
  const setRegion = useSetClusterRegion();
  const del = useDeleteCluster();
  const toast = useToast();
  const navigate = useNavigate();
  const init = { name: cluster.name, description: cluster.description, environment_id: cluster.environment_id ?? "", abbr: cluster.abbr ?? "", icon: cluster.icon ?? "", region: cluster.region ?? "" };
  const [f, setF] = useState(init);
  const [deleting, setDeleting] = useState(false);
  const [delErr, setDelErr] = useState("");
  const blocking = envs.filter((e) => e.cluster_id === cluster.id);
  const dirty = (Object.keys(init) as (keyof typeof init)[]).some((k) => init[k] !== f[k]);
  const busy = save.isPending || setRegion.isPending;

  const submit = async () => {
    try {
      const { region, ...rest } = f;
      if ((Object.keys(rest) as (keyof typeof rest)[]).some((k) => init[k] !== rest[k])) {
        await save.mutateAsync({ id: cluster.id, name: rest.name.trim(), description: rest.description, environment_id: rest.environment_id || null, abbr: rest.abbr, icon: rest.icon });
      }
      if (region !== init.region) await setRegion.mutateAsync({ id: cluster.id, region });
      toast("Cluster saved");
    } catch (e) {
      toast(errorText(e), "error");
    }
  };

  return (
    <div className="split">
      <Card title="Cluster" icon={<span className="hd-ic"><Settings className="i" /></span>}>
        <form
          onSubmit={(e) => {
            e.preventDefault();
            void submit();
          }}
        >
          <div className="setrow">
            <div className="grow">
              <b>Name</b>
            </div>
            <Input aria-label="Name" required maxLength={63} value={f.name} onChange={(e) => setF({ ...f, name: e.target.value })} className="!w-64" />
          </div>
          <div className="setrow">
            <div className="grow">
              <b>Region / site</b>
              <p>Free text, shown on the cluster card.</p>
            </div>
            <Input aria-label="Region" maxLength={63} value={f.region} onChange={(e) => setF({ ...f, region: e.target.value })} placeholder="eu-west" className="!w-64" />
          </div>
          <div className="setrow">
            <div className="grow">
              <b>Description</b>
            </div>
            <TextArea aria-label="Description" rows={2} maxLength={500} value={f.description} onChange={(e) => setF({ ...f, description: e.target.value })} className="!w-64 font-sans text-sm-dense" />
          </div>
          <div className="setrow">
            <div className="grow">
              <b>Badge</b>
              <p>Up to 4 letters, or an image (PNG, JPEG, WebP or SVG, up to 128 KB).</p>
            </div>
            <div className="row wrap">
              <ClusterBadge c={{ name: f.name || "?", abbr: f.abbr, icon: f.icon || null }} size={32} />
              <Input className="!w-20 text-center uppercase" maxLength={4} value={f.abbr} onChange={(e) => setF({ ...f, abbr: e.target.value.replace(/[^a-z0-9]/gi, "").toUpperCase() })} placeholder={initials({ name: f.name || "?" })} aria-label="Abbreviation" />
              <label className="btn sm">
                Upload
                <input
                  type="file"
                  accept="image/png,image/jpeg,image/webp,image/gif,image/svg+xml"
                  className="sr-only"
                  onChange={async (e) => {
                    const file = e.target.files?.[0];
                    e.target.value = "";
                    if (!file) return;
                    try {
                      const url = await imageToDataUrl(file);
                      if (url.length > 128 * 1024) toast("That image is larger than 128 KB", "error");
                      else setF((cur) => ({ ...cur, icon: url }));
                    } catch {
                      toast("Could not read that image", "error");
                    }
                  }}
                />
              </label>
              {f.icon && (
                <button type="button" className="btn sm ghost" onClick={() => setF({ ...f, icon: "" })}>
                  Remove image
                </button>
              )}
            </div>
          </div>
          <div className="setrow">
            <div className="grow">
              <b>Environment</b>
              <p>Optional: the stage this cluster serves.</p>
            </div>
            <div style={{ minWidth: 220 }}>
              <Select aria-label="Environment" value={f.environment_id} onChange={(e) => setF({ ...f, environment_id: e.target.value })}>
                <option value="">None</option>
                {envs.map((e) => (
                  <option key={e.id} value={e.id}>
                    {e.name}
                  </option>
                ))}
              </Select>
            </div>
          </div>
          <div className="setrow">
            <div className="grow">
              <b>Tags</b>
            </div>
            <TagEditor kind="cluster" id={cluster.id} />
          </div>
          <div className="row mt" style={{ justifyContent: "flex-end" }}>
            <button type="button" className="btn" disabled={!dirty || busy} onClick={() => setF(init)}>
              Reset
            </button>
            <button type="submit" className="btn pri" disabled={!dirty || busy || !f.name.trim()}>
              {busy && <Loader2 className="i animate-spin" />}
              Save changes
            </button>
          </div>
        </form>
      </Card>

      <div className="col">
        <AgentUpdatesCard />
        <Card title="Danger zone" icon={<span className="hd-ic"><TriangleAlert className="i" /></span>}>
          <div className="setrow">
            <div className="grow">
              <b>Delete cluster</b>
              <p>{blocking.length ? `${blocking.length} environment${blocking.length === 1 ? "" : "s"} still target this cluster; move them first.` : "Its nodes stay enrolled and become unassigned. Nothing is uninstalled."}</p>
            </div>
            <button type="button" className="btn danger sm" disabled={blocking.length > 0} title={blocking.length ? "Move its environments to another cluster first" : undefined} onClick={() => setDeleting(true)}>
              <Trash2 className="i" />
              Delete
            </button>
          </div>
          {blocking.length > 0 && (
            <div className="row wrap mt" style={{ gap: 4 }}>
              {blocking.map((e) => (
                <EnvLink key={e.id} env={e} className="badge b-line" />
              ))}
            </div>
          )}
        </Card>
      </div>

      {deleting && (
        <Confirm
          open
          onOpenChange={(o) => {
            if (!o) {
              setDeleting(false);
              setDelErr("");
            }
          }}
          title={`Delete cluster “${cluster.name}”?`}
          body={
            <div className="col" style={{ gap: 8 }}>
              <p>Its nodes stay enrolled and become unassigned. Nothing is uninstalled from the machines.</p>
              {delErr && (
                <p role="alert" className="t-bad sm">
                  {delErr}
                </p>
              )}
            </div>
          }
          confirmLabel="Delete"
          busy={del.isPending}
          onConfirm={() => {
            setDelErr("");
            del.mutate(cluster.id, {
              onSuccess: () => {
                toast(`Cluster “${cluster.name}” deleted`);
                void navigate({ to: "/clusters" });
              },
              // 409 names the environments that still live here.
              onError: (e) => setDelErr(errorText(e)),
            });
          }}
        />
      )}
    </div>
  );
}

/** The agent auto-update window. It is one setting for the whole fleet, edited under Forge updates. */
function AgentUpdatesCard() {
  const q = useAutoUpdate();
  const a = q.data;

  return (
    <Card title="Agent updates" icon={<span className="hd-ic"><Download className="i" /></span>} aside={<Link to="/admin/updates" className="btn sm">Forge updates</Link>}>
      {q.error ? (
        <ErrorNote error={q.error} />
      ) : q.isLoading ? (
        <Skeleton rows={2} />
      ) : !a ? (
        <p className="sm muted">This server has no automatic agent updates.</p>
      ) : (
        <>
          <div className="setrow">
            <div className="grow">
              <b>Agent auto-update</b>
              <p>{a.batch > 0 ? `For every cluster; ${a.batch} node${a.batch === 1 ? "" : "s"} at a time.` : "For every cluster."}</p>
            </div>
            <Pill tone={a.enabled ? "ok" : "line"}>{a.enabled ? "on" : "off"}</Pill>
          </div>
          <div className="setrow">
            <div className="grow">
              <b>Maintenance window</b>
              <p>When automatic updates may run. A per-cluster window is not available.</p>
            </div>
            <span className="sm mono" title={a.timezone}>
              {a.days.length ? a.days.map((d) => d[0]!.toUpperCase() + d.slice(1)).join(", ") : "Every day"} {a.start}–{a.end} {a.timezone}
            </span>
          </div>
        </>
      )}
    </Card>
  );
}
