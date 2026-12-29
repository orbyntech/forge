// Deployments tab of a service: every deploy, then the releases made from YAML
// and the copies they run.
import { FileCode2, History, Loader2, RotateCcw, Rocket, Server as ServerIcon, Undo2 } from "lucide-react";
import { useState } from "react";

import { artifactLabel, useRedeployRelease, useRelease, useReleases, useRollback, useSlots } from "../../api/deployments";
import { useServers } from "../../api/hooks";
import { nodeName, type Service } from "../../api/types";
import { DEPLOY_SOURCE_LABEL, feedDeployActive, useDeploymentFeed, type FeedDeployment } from "../../api/workloads";
import { errorText, useToast } from "../../app/toast";
import { CodeView } from "../CodeField";
import { PrincipalName } from "../PrincipalName";
import { Confirm, CopyButton, Drawer, ErrorNote, Skeleton, Table, Td, ago, time } from "../ui";
import { DataTable, type Column } from "../ui/datatable";
import { Card, FEmpty, Pill, StatusBadge } from "../ui/forge";
import { ApplyYamlDialog } from "./ApplyYamlDialog";
import { DeploymentDrawer } from "./DeploymentDrawer";
import { FeedDeploymentDrawer } from "./FeedDeploymentDrawer";
import { shortId } from "../../lib/shortId";

const icon = (i: React.ReactNode) => <span className="hd-ic">{i}</span>;
const words = (s: string) => s.replace(/_/g, " ");
const statusLabel = (s: string) => (s === "running" ? "in progress" : words(s));
const statusTone = (s: string) => (s === "succeeded" ? "ok" : s === "failed" || s === "aborted" ? "bad" : s === "rolled_back" ? "warn" : "");

function took(d: FeedDeployment): string {
  if (!d.finished_at || d.finished_at < d.created_at) return "—";
  const s = Math.max(1, Math.round((d.finished_at - d.created_at) / 1000));
  return s < 60 ? `${s}s` : `${Math.floor(s / 60)}m ${s % 60}s`;
}

const DEPLOYS: Column<FeedDeployment>[] = [
  {
    id: "status",
    header: "Status",
    sort: (d) => d.status,
    cell: (d) => (
      <span className="row" style={{ gap: 6 }}>
        <StatusBadge status={d.status === "running" ? "deploying" : d.status} label={statusLabel(d.status)} />
        {feedDeployActive(d) && <Loader2 className="i animate-spin" aria-label="In progress" />}
      </span>
    ),
  },
  { id: "trigger", header: "Trigger", sort: (d) => d.source, cell: (d) => (d.source === "release" && d.kind && d.kind !== "apply" ? (d.kind === "rollback" ? "Rollback" : "Automatic rollback") : DEPLOY_SOURCE_LABEL[d.source]) },
  { id: "release", header: "Release", sort: (d) => Number(d.release ?? 0), cell: (d) => (d.release ? <span className="mono">#{d.release}</span> : <span className="faint">—</span>) },
  { id: "by", header: "By", cell: (d) => (d.principal ? <PrincipalName value={d.principal} /> : "—") },
  { id: "when", header: "Started", sort: (d) => -d.created_at, cell: (d) => <span title={time(d.created_at)}>{ago(d.created_at)}</span> },
  { id: "took", header: "Took", right: true, cell: (d) => <span className="mono sm">{took(d)}</span> },
];

export function ReleasesTab({ app, swarm = false }: { app: Service; swarm?: boolean }) {
  const toast = useToast();
  const releases = useReleases(app.id);
  const feed = useDeploymentFeed({ service: app.id, limit: 50 });
  const slots = useSlots(app.id);
  const nodes = useServers().data ?? [];
  const hostOf = (id: string) => {
    const n = nodes.find((x) => x.id === id);
    return n ? nodeName(n) : shortId(id);
  };
  const rollback = useRollback();
  const redeploy = useRedeployRelease();
  const [openRow, setOpenRow] = useState<FeedDeployment>();
  const [openDep, setOpenDep] = useState<string>();
  const [openRel, setOpenRel] = useState<number>();
  const [applyOpen, setApplyOpen] = useState(false);
  const [confirmRollback, setConfirmRollback] = useState(false);
  const [rollout, setRollout] = useState<number>();

  const current = slots.data?.current_release || 0;
  const list = releases.data ?? [];
  const hasPrevious = list.some((r) => r.number < current);

  const doRollback = () =>
    rollback.mutate(
      { appId: app.id },
      {
        onSuccess: (r) => {
          setConfirmRollback(false);
          toast(`Rolling back to release ${r.deployment.release_number || "—"}`);
          if (r.deployment.id) setOpenDep(r.deployment.id);
        },
        onError: (e) => toast(errorText(e), "error"),
      },
    );
  const doRollout = (n: number) =>
    redeploy.mutate(
      { appId: app.id, release: n },
      {
        onSuccess: (r) => {
          setRollout(undefined);
          toast(`Rolling out release ${n}`);
          if (r.deployment.id) setOpenDep(r.deployment.id);
        },
        onError: (e) => toast(errorText(e), "error"),
      },
    );
  const latest = list.find((r) => r.number === current);
  const copies = slots.data?.slots ?? [];
  const applyYaml = (
    <button type="button" className="btn sm" onClick={() => setApplyOpen(true)}>
      <FileCode2 className="i" />
      Apply YAML
    </button>
  );

  return (
    <div className="col" style={{ gap: 14 }}>
      <DataTable
        rows={feed.data}
        rowKey={(d) => d.id}
        columns={DEPLOYS}
        quick={{ get: (d) => d.status, label: statusLabel, tone: statusTone }}
        facets={[{ label: "Trigger", get: (d) => DEPLOY_SOURCE_LABEL[d.source] }]}
        onRow={setOpenRow}
        noun="deploys"
        pageSize={10}
        loading={feed.isPending}
        error={feed.error}
        storageKey="service-deploys"
        empty={
          <FEmpty icon={<Rocket className="i" />} title="No deploys yet">
            Deploy starts the service on its nodes with its current settings. Each deploy is listed here.
          </FEmpty>
        }
      />

      {releases.isPending || slots.isPending ? (
        <Card title="Releases" icon={icon(<History className="i" />)}>
          <Skeleton rows={3} />
        </Card>
      ) : releases.isError ? (
        <Card title="Releases" icon={icon(<History className="i" />)} aside={applyYaml}>
          <ErrorNote error={releases.error} />
        </Card>
      ) : !list.length ? (
        <Card title="Releases" icon={icon(<History className="i" />)} aside={applyYaml}>
          <p className="sm muted" style={{ margin: 0 }}>
            None yet. A release is a numbered version made each time you apply a deployment YAML. It lets you roll back, and roll out in steps with approvals.
          </p>
        </Card>
      ) : (
          <Card
            title="Releases"
            sub={current ? <>Current release <b className="mono">#{current}</b>{latest && <span className="mono"> · {artifactLabel(latest.artifact)}</span>}</> : "No release is running."}
            flush
            icon={icon(<History className="i" />)}
            aside={
              <>
                {applyYaml}
                <button
                  type="button"
                  className="btn sm"
                  disabled={!hasPrevious || rollback.isPending}
                  title={hasPrevious ? "Roll back to the release before the current one" : "There is no earlier release to roll back to"}
                  onClick={() => setConfirmRollback(true)}
                >
                  <Undo2 className="i" />
                  Roll back
                </button>
              </>
            }
          >
            <Table head={["Release", "Artifact", "Description", "Created", ""]}>
              {list.map((r) => (
                <tr key={r.id || r.number}>
                  <Td>
                    <span className="row" style={{ gap: 6 }}>
                      <button type="button" className="linkbtn mono" onClick={() => setOpenRel(r.number)} title="Show the YAML it was made from">
                        #{r.number}
                      </button>
                      {r.number === current && <Pill tone="ok">current</Pill>}
                    </span>
                  </Td>
                  <Td className="max-w-80">
                    <span className="mono sm block truncate" title={artifactLabel(r.artifact)}>
                      {artifactLabel(r.artifact)}
                    </span>
                  </Td>
                  <Td className="max-w-64">
                    <span className="block truncate" title={r.description}>
                      {r.description || "—"}
                    </span>
                  </Td>
                  <Td className="whitespace-nowrap" title={time(r.created_at)}>
                    {ago(r.created_at)}
                  </Td>
                  <Td className="text-right">
                    {r.number !== current && (
                      <button type="button" className="btn sm" disabled={redeploy.isPending} title={`Roll out release ${r.number} again`} onClick={() => setRollout(r.number)}>
                        <RotateCcw className="i" />
                        Roll out again
                      </button>
                    )}
                  </Td>
                </tr>
              ))}
            </Table>
          </Card>
      )}

      {slots.isError ? (
        <Card title="Copies" icon={icon(<ServerIcon className="i" />)}>
          <ErrorNote error={slots.error} />
        </Card>
      ) : copies.length > 0 ? (
        <Card title="Copies" icon={icon(<ServerIcon className="i" />)} sub="What each node runs of a release, and its share of the traffic." flush>
          <Table head={["Node", "Slot", "Release", "Traffic", "State", "Ports"]}>
            {copies.map((c) => (
              <tr key={`${c.server_id}/${c.slot}`}>
                <Td>{hostOf(c.server_id)}</Td>
                <Td className="mono">{c.slot || "—"}</Td>
                <Td className="mono">{c.release_number ? `#${c.release_number}` : "—"}</Td>
                <Td className="mono">{c.weight}%</Td>
                <Td>
                  <StatusBadge status={c.state} />
                </Td>
                <Td className="mono">
                  {Object.entries(c.ports)
                    .map(([k, v]) => `${k}→${v}`)
                    .join(", ") || "—"}
                </Td>
              </tr>
            ))}
          </Table>
        </Card>
      ) : (
        swarm && list.length > 0 && <p className="sm muted" style={{ margin: 0 }}>Docker Swarm places this service&apos;s tasks; the Swarm tab shows where they run.</p>
      )}

      {confirmRollback && (
        <Confirm
          open
          onOpenChange={(o) => !o && setConfirmRollback(false)}
          title="Roll back"
          body={`Roll back to the release before the current one? Copies of ${app.name} are replaced following the release's rollout policy.`}
          confirmLabel="Roll back"
          busy={rollback.isPending}
          onConfirm={doRollback}
        />
      )}
      {rollout !== undefined && (
        <Confirm
          open
          onOpenChange={(o) => !o && setRollout(undefined)}
          title={`Roll out release ${rollout}`}
          body={`Deploy release ${rollout} of ${app.name} again? Running copies are replaced following its rollout policy.`}
          confirmLabel="Roll out"
          busy={redeploy.isPending}
          onConfirm={() => doRollout(rollout)}
        />
      )}
      {openRel !== undefined && <ReleaseSource appId={app.id} number={openRel} onClose={() => setOpenRel(undefined)} />}
      {applyOpen && (
        <ApplyYamlDialog
          swarm={swarm}
          onClose={() => setApplyOpen(false)}
          onStarted={(id) => {
            setApplyOpen(false);
            if (id) setOpenDep(id);
          }}
        />
      )}
      {openRow && <FeedDeploymentDrawer row={feed.data?.find((d) => d.id === openRow.id) ?? openRow} onClose={() => setOpenRow(undefined)} />}
      {openDep && <DeploymentDrawer id={openDep} hostOf={hostOf} onClose={() => setOpenDep(undefined)} />}
    </div>
  );
}

function ReleaseSource({ appId, number, onClose }: { appId: string; number: number; onClose: () => void }) {
  const r = useRelease(appId, number);
  return (
    <Drawer open wide onOpenChange={(o) => !o && onClose()} title={`Release #${number}`}>
      {r.isPending ? (
        <Skeleton rows={6} />
      ) : r.isError ? (
        <ErrorNote error={r.error} />
      ) : (
        <div className="space-y-3 text-sm-dense">
          <dl className="grid grid-cols-[8rem_minmax(0,1fr)] gap-x-3 gap-y-1 text-xs">
            <dt className="text-muted">Artifact</dt>
            <dd className="truncate font-mono text-2xs" title={artifactLabel(r.data.artifact)}>
              {artifactLabel(r.data.artifact)}
            </dd>
            <dt className="text-muted">Strategy</dt>
            <dd>{r.data.policy?.strategy ?? "—"}</dd>
            <dt className="text-muted">Created</dt>
            <dd title={time(r.data.created_at)}>
              {ago(r.data.created_at)} by <PrincipalName value={r.data.created_by} />
            </dd>
            <dt className="text-muted">Source SHA-256</dt>
            <dd className="truncate font-mono text-2xs" title={r.data.source_sha256 ?? ""}>
              {r.data.source_sha256 ?? "—"}
            </dd>
          </dl>
          {r.data.source ? (
            <div>
              <div className="mb-1 flex justify-end">
                <CopyButton text={r.data.source} />
              </div>
              <CodeView lang="yaml" aria-label="Release source" minLines={10} maxLines={32} value={r.data.source} />
            </div>
          ) : (
            <p className="text-xs text-muted">This release has no stored source.</p>
          )}
        </div>
      )}
    </Drawer>
  );
}
