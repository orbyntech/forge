// Container (design/plans/mockups/container.html): one Docker container on a
// node, with the same structure as the service page. A shell opens in the
// bottom dock, so it has no tab.
import { Link, useNavigate, useParams, useSearch } from "@tanstack/react-router";
import { AlertTriangle, Box, Boxes, Eye, KeyRound, Loader2, Play, RefreshCw, RotateCw, ScrollText, Server as ServerIcon, Square, SquareTerminal, Tag, Trash2 } from "lucide-react";
import { type ReactNode, useState } from "react";

import { useWorkloads } from "../api/explorer";
import { useContainerAction, useContainerInspect, useServer } from "../api/hooks";
import { nodeName, type ContainerInspect } from "../api/types";
import { useCrumbs } from "../app/crumbs";
import type { ContainerTab } from "../app/router";
import { useTerminals } from "../app/terminals";
import { errorText, useToast } from "../app/toast";
import { AdoptContainerDialog } from "../components/AdoptContainer";
import { Boundary } from "../components/Boundary";
import { ContainerEnvironment } from "../components/containers/ContainerEnvironment";
import { ContainerLabels } from "../components/containers/ContainerLabels";
import { ContainerLogTab } from "../components/containers/ContainerLogTab";
import { ContainerOverview, type ContainerPlace } from "../components/containers/ContainerOverview";
import { useContainerOwner, type ContainerOwner } from "../components/containers/owner";
import { Confirm, CopyIcon, ErrorNote, IconButton, Skeleton, ago, time } from "../components/ui";
import { Card, FEmpty, Hint, Pill, StatusBadge, TabBar } from "../components/ui/forge";
import { KindBadge, ProjectTile } from "../components/workloads/bits";
import { shortId } from "../lib/shortId";

type Act = "start" | "stop" | "restart" | "remove";
const VERB: Record<Act, string> = { start: "Start", stop: "Stop", restart: "Restart", remove: "Remove" };

/** One Docker container on a node: overview, logs, environment and labels, each a URL tab. */
export function ContainerDetail() {
  const { nodeId, containerId } = useParams({ from: "/nodes/$nodeId/containers/$containerId" });
  return <ContainerPage key={`${nodeId}/${containerId}`} nodeId={nodeId} containerId={containerId} />;
}

function ContainerPage({ nodeId, containerId }: { nodeId: string; containerId: string }) {
  const tab: ContainerTab = useSearch({ from: "/nodes/$nodeId/containers/$containerId" }).tab ?? "overview";
  const navigate = useNavigate();
  const toast = useToast();
  const node = useServer(nodeId);
  const n = node.data;
  const online = n?.status === "online";
  const q = useContainerInspect(nodeId, containerId, { enabled: online });
  const act = useContainerAction(nodeId);
  const terminals = useTerminals();
  const [confirm, setConfirm] = useState<Act>();
  const [adopting, setAdopting] = useState(false);

  const c = q.data?.result;
  const id = c?.id || containerId;
  const since = c?.running ? c.started_at : c?.finished_at;
  const place = useContainerPlace(nodeId, c);
  const { owner } = place;
  const nodeLabel = n ? nodeName(n) : shortId(nodeId);
  const title = c?.name || containerId.slice(0, 12);
  useCrumbs([{ label: "Nodes", to: "/nodes" }, { label: nodeLabel, to: `/nodes/${nodeId}` }, { label: title }]);

  const setTab = (t: ContainerTab) =>
    void navigate({ to: "/nodes/$nodeId/containers/$containerId", params: { nodeId, containerId }, search: { tab: t === "overview" ? undefined : t }, replace: true });

  const run = (op: Act) =>
    act.mutate(
      { op, id },
      {
        onSuccess: (r) => {
          if (r.status === "failed") {
            toast(r.error ?? `${VERB[op]} failed`, "error");
            return;
          }
          toast(r.status === "running" ? `${VERB[op]} started; follow it in Jobs` : `${VERB[op]} ${title}: done`);
          if (op === "remove") void navigate({ to: "/nodes/$nodeId", params: { nodeId }, search: { tab: "containers" } });
          else void q.refetch();
        },
        onError: (e) => toast(errorText(e), "error"),
      },
    );

  const why = !online ? `The node's agent is ${n?.status ?? "offline"}` : act.isPending ? "Another action is running" : !c ? "The container's details have not loaded" : undefined;
  const pending = act.isPending ? act.variables?.op : undefined;
  const button = (op: Act, icon: ReactNode, onClick: () => void, danger = false) => (
    <button type="button" className={`btn ${danger ? "danger" : ""}`} disabled={!!why} title={why} onClick={onClick}>
      {pending === op ? <Loader2 className="i animate-spin" /> : icon}
      {VERB[op]}
    </button>
  );

  const inspectError = q.data?.status === "failed" ? (q.data.error ?? "Inspecting the container failed") : q.error;
  const missing = q.data?.status === "failed" && /no such container|not found|404/i.test(q.data.error ?? "");

  return (
    <>
      <div className="phead ct-head">
        <div className="ph-t">
          <h1>
            {place.project ? (
              <ProjectTile project={place.project} letter={owner?.name[0]} />
            ) : (
              <span className="tile" aria-hidden>
                <Box className="i" />
              </span>
            )}
            <span className="ct-name">{title}</span>
            {c && <StatusBadge status={c.state} />}
          </h1>
          <p className="row wrap" style={{ gap: 6 }}>
            {owner ? (
              <KindBadge runtime={owner.kind === "stack" ? "compose-service" : owner.app.runtime} />
            ) : (
              c && place.ownerReady && (
                <Pill tone="line">
                  <Box className="i" />
                  Unmanaged
                </Pill>
              )
            )}
            {c?.image && <span className="mono sm ct-img">{c.image}</span>}
            <span className="ct-id">
              <span className="mono sm" title={id}>
                {id.slice(0, 12)}
              </span>
              <CopyIcon text={id} label="Copy container ID" />
            </span>
            {since && (
              <span className="sm faint" title={time(since)}>
                {c?.running ? "started" : "stopped"} {ago(since)}
              </span>
            )}
          </p>
        </div>
        <div className="acts">
          <IconButton label="Refresh" onClick={() => void q.refetch()} disabled={!online}>
            <RefreshCw className={`size-4 ${q.isFetching ? "animate-spin" : ""}`} />
          </IconButton>
          {c && !c.running ? button("start", <Play className="i" />, () => run("start")) : button("stop", <Square className="i" />, () => setConfirm("stop"))}
          {button("restart", <RotateCw className="i" />, () => setConfirm("restart"))}
          <button
            type="button"
            className="btn"
            disabled={!online || !c?.running}
            title={!online ? why : c?.running ? "Open a shell inside the container, in the bottom dock" : "The container is not running"}
            onClick={() => n && terminals.openContainer(n, { id, name: c?.name })}
          >
            <SquareTerminal className="i" />
            Terminal
          </button>
          {button("remove", <Trash2 className="i" />, () => setConfirm("remove"), true)}
        </div>
      </div>

      {node.isError ? (
        <Card>
          <FEmpty icon={<ServerIcon className="i" />} title="Node not found" action={<Link to="/nodes" className="btn sm">All nodes</Link>}>
            {errorText(node.error)}
          </FEmpty>
        </Card>
      ) : n && !online ? (
        <Card>
          <FEmpty icon={<ServerIcon className="i" />} title={`${nodeLabel} is ${n.status}`} action={<Link to="/nodes/$nodeId" params={{ nodeId }} className="btn sm">Open node</Link>}>
            The node's agent must be online to inspect, log into or control its containers.
          </FEmpty>
        </Card>
      ) : missing ? (
        <Card>
          <FEmpty icon={<Box className="i" />} title="Container not found" action={<Link to="/nodes/$nodeId" params={{ nodeId }} search={{ tab: "containers" }} className="btn sm">The node's containers</Link>}>
            It was removed, or it is not a container on {nodeLabel}.
          </FEmpty>
        </Card>
      ) : (
        <>
          {c && <StateNote c={c} />}
          {c && place.ownerReady && !owner && (
            <div className="mb ct-env">
              <Hint>
                <span className="grow">Forge does not manage this container. Adopt it as a service to deploy it, set its variables and collect its output.</span>
                <button type="button" className="btn sm" onClick={() => setAdopting(true)}>
                  <Boxes className="i" />
                  Adopt
                </button>
              </Hint>
            </div>
          )}
          <TabBar<ContainerTab>
            value={tab}
            onChange={setTab}
            label="Container sections"
            tabs={[
              { id: "overview", label: "Overview", icon: <Eye className="i" /> },
              { id: "logs", label: "Logs", icon: <ScrollText className="i" /> },
              { id: "environment", label: "Environment", icon: <KeyRound className="i" />, count: c?.env_keys.length },
              { id: "labels", label: "Labels", icon: <Tag className="i" />, count: c ? Object.keys(c.labels).length : undefined },
            ]}
          />
          {!!inspectError && <ErrorNote error={inspectError} />}
          {c ? (
            <div key={tab} className="view-enter mt">
              <Boundary label={`the ${tab} tab`}>
                {tab === "logs" ? (
                  <ContainerLogTab server={nodeId} name={c.name} containerId={id} labels={c.labels} />
                ) : tab === "environment" ? (
                  <ContainerEnvironment nodeId={nodeId} containerId={id} names={c.env_keys} owner={owner} />
                ) : tab === "labels" ? (
                  <ContainerLabels labels={c.labels} />
                ) : (
                  <ContainerOverview c={c} node={n} nodeId={nodeId} place={place} />
                )}
              </Boundary>
            </div>
          ) : (
            !inspectError && <Skeleton rows={6} />
          )}
        </>
      )}

      {confirm && (
        <Confirm
          open
          onOpenChange={(o) => !o && setConfirm(undefined)}
          title={`${VERB[confirm]} ${title}?`}
          body={confirmText(confirm, nodeLabel, owner)}
          confirmLabel={VERB[confirm]}
          onConfirm={() => {
            run(confirm);
            setConfirm(undefined);
          }}
        />
      )}
      {adopting && c && <AdoptContainerDialog serverId={nodeId} container={c.name} onClose={() => setAdopting(false)} />}
    </>
  );
}

/** Where a container belongs: its owner, and that owner's environment and project. */
function useContainerPlace(server: string, c: ContainerInspect | undefined): ContainerPlace {
  const { owner, ready } = useContainerOwner(server, c?.name, c?.labels, !!c);
  const w = useWorkloads();
  const envId = owner?.kind === "stack" ? owner.environmentId : owner?.app.environment_id;
  const environment = w.environments.find((e) => e.id === envId);
  const project = w.projects.find((p) => p.id === environment?.project_id);
  return { owner, ownerReady: ready, environment, project };
}

/** Why the container is not simply running, when it is not. */
function StateNote({ c }: { c: ContainerInspect }) {
  if (c.state === "restarting")
    return (
      <div className="mb">
        <Hint tone="warn" icon={<AlertTriangle className="i" />}>
          Docker keeps restarting this container{c.exit_code !== undefined && <>; it last exited with code <b>{c.exit_code}</b></>}. The Logs tab shows its last output.
        </Hint>
      </div>
    );
  if (c.state !== "exited" && c.state !== "dead") return null;
  return (
    <div className="mb">
      <Hint tone={c.exit_code ? "bad" : undefined} icon={c.exit_code ? <AlertTriangle className="i" /> : undefined}>
        Exited{c.exit_code !== undefined && <> with code <b>{c.exit_code}</b></>}
        {c.finished_at && <>, {ago(c.finished_at)}</>}.{c.exit_code ? " Check its last output on the Logs tab before you start it again." : ""}
      </Hint>
    </div>
  );
}

function confirmText(op: Act, node: string, owner: ContainerOwner): string {
  if (op === "stop") return `Stops the container on ${node}. Anything that connects to it fails until it is started again.`;
  if (op === "restart") return `Restarts the container on ${node}. Expect a short outage.`;
  const stack = owner?.kind === "stack" ? owner.name : owner?.stackName;
  const again = stack ? ` Deploy the stack ${stack} again to recreate it.` : owner ? ` Deploy ${owner.name} again to recreate it.` : "";
  return `Stops and deletes the container on ${node}. Named volumes and bind-mounted data are kept.${again}`;
}
