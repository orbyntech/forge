// One release rollout, live: its steps, events and controls.
import { Check, Loader2, Pause, Play, Square, ThumbsDown, ThumbsUp } from "lucide-react";
import { useState } from "react";

import { deploymentActive, useControlDeployment, useDeployment, type DeploymentControl } from "../../api/deployments";
import { errorText, useToast } from "../../app/toast";
import { Button, Confirm, CopyButton, Drawer, ErrorNote, Skeleton, Status, ago, duration, time } from "../ui";

const Num = ({ children }: { children: React.ReactNode }) => <span className="font-mono text-2xs tabular-nums">{children}</span>;

const levelClass = { info: "text-muted", warn: "text-warn", error: "text-bad" } as const;

export function DeploymentDrawer({ id, hostOf, onClose }: { id: string; hostOf: (id: string) => string; onClose: () => void }) {
  const toast = useToast();
  const d = useDeployment(id);
  const control = useControlDeployment();
  const [confirm, setConfirm] = useState<"abort" | "reject">();
  const [pressed, setPressed] = useState<DeploymentControl>();

  const run = (action: DeploymentControl) => {
    setPressed(action);
    control.mutate(
      { id, action },
      {
        onSuccess: () => {
          setConfirm(undefined);
          toast(`Deployment ${action === "abort" ? "aborted" : action === "reject" ? "rejected" : action === "approve" ? "approved" : action === "pause" ? "paused" : "resumed"}`);
        },
        onError: (e) => toast(errorText(e), "error"),
      },
    );
  };
  const spin = (a: DeploymentControl) => control.isPending && pressed === a && <Loader2 className="size-4 animate-spin" />;

  const v = d.data;
  const active = deploymentActive(v);
  return (
    <Drawer open wide onOpenChange={(o) => !o && onClose()} title={v?.service ? `Deployment of ${v.service}` : "Deployment"}>
      {d.isPending ? (
        <Skeleton rows={6} />
      ) : d.isError ? (
        <ErrorNote error={d.error} />
      ) : (
        <div className="space-y-4 text-sm-dense">
          <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
            <Status value={d.data.state} />
            <span>
              Release <Num>#{d.data.release_number}</Num>
              {d.data.from_release ? (
                <span className="text-muted">
                  {" "}
                  (from <Num>#{d.data.from_release}</Num>)
                </span>
              ) : null}
            </span>
            <span className="text-xs text-muted">{d.data.strategy || "—"}</span>
            <span className="text-xs text-muted">{d.data.kind.replace("_", " ")}</span>
            <span className="text-xs text-muted" title={time(d.data.created_at)}>
              started {ago(d.data.created_at)}
            </span>
            {active && <Loader2 className="size-3.5 animate-spin text-accent" aria-label="Live" />}
          </div>
          {(active && d.data.can_control) || (d.data.state === "awaiting_approval" && d.data.can_approve) ? (
            <div className="flex flex-wrap gap-1.5">
              {d.data.state === "awaiting_approval" && d.data.can_approve && (
                <>
                  <Button variant="primary" disabled={control.isPending} onClick={() => run("approve")}>
                    {spin("approve") || <ThumbsUp className="size-4" />} Approve
                  </Button>
                  <Button variant="danger" disabled={control.isPending} onClick={() => setConfirm("reject")}>
                    <ThumbsDown className="size-4" /> Reject
                  </Button>
                </>
              )}
              {active && d.data.can_control && (
                <>
                  {d.data.state === "paused" ? (
                    <Button disabled={control.isPending} onClick={() => run("resume")}>
                      {spin("resume") || <Play className="size-4" />} Resume
                    </Button>
                  ) : (
                    <Button disabled={control.isPending} onClick={() => run("pause")}>
                      {spin("pause") || <Pause className="size-4" />} Pause
                    </Button>
                  )}
                  <Button variant="danger" disabled={control.isPending} onClick={() => setConfirm("abort")}>
                    <Square className="size-4" /> Abort
                  </Button>
                </>
              )}
            </div>
          ) : null}
          {d.data.error && <p className="rounded-md bg-bad-soft px-3 py-2 text-xs break-words text-bad select-text">{d.data.error}</p>}
          <div>
            <div className="mb-1 text-xs font-medium text-muted">Steps</div>
            {d.data.steps.length ? (
              <ol className="space-y-0.5 text-xs">
                {d.data.steps.map((s, i) => {
                  const done = i < d.data.step;
                  const now = i === d.data.step && active;
                  const ran = d.data.step_times[i];
                  return (
                    <li key={i} className={`flex items-start gap-2 ${done ? "text-muted" : now ? "text-fg" : "text-faint"}`}>
                      <span className="mt-0.5 grid size-3.5 shrink-0 place-items-center">
                        {done ? <Check className="size-3.5 text-ok" /> : now ? <Loader2 className="size-3.5 animate-spin text-accent" /> : <span className="font-mono text-[10px]">{i + 1}</span>}
                      </span>
                      <span className="min-w-0 flex-1">{s}</span>
                      {ran && (
                        <span className="shrink-0 text-2xs text-faint tabular-nums" title={`Started ${time(ran.started_at)}`}>
                          {ran.finished_at ? duration(ran.finished_at - ran.started_at) : `since ${new Date(ran.started_at).toLocaleTimeString()}`}
                        </span>
                      )}
                    </li>
                  );
                })}
              </ol>
            ) : (
              <p className="text-xs text-muted">—</p>
            )}
          </div>
          <div>
            <div className="mb-1 flex items-center justify-between">
              <span className="text-xs font-medium text-muted">Events</span>
              {d.data.events.length > 0 && <CopyButton text={d.data.events.map((e) => `${time(e.at)} ${e.level} ${e.server_id ? hostOf(e.server_id) + " " : ""}${e.message}`).join("\n")} />}
            </div>
            {d.data.events.length ? (
              <div className="max-h-[40vh] overflow-auto rounded-md border border-line bg-panel-2 p-2 font-mono text-2xs select-text">
                {d.data.events.map((e) => (
                  <div key={e.seq} className="flex gap-2">
                    <span className="shrink-0 text-faint tabular-nums" title={time(e.at)}>
                      {e.at ? new Date(e.at).toLocaleTimeString() : "—"}
                    </span>
                    {e.server_id && (
                      <span className="max-w-32 shrink-0 truncate text-muted" title={e.server_id}>
                        {hostOf(e.server_id)}
                      </span>
                    )}
                    <span className={`min-w-0 break-words ${levelClass[e.level]}`}>{e.message}</span>
                  </div>
                ))}
              </div>
            ) : (
              <p className="text-xs text-muted">No events yet.</p>
            )}
          </div>
        </div>
      )}
      {confirm && (
        <Confirm
          open
          onOpenChange={(o) => !o && setConfirm(undefined)}
          title={confirm === "abort" ? "Abort deployment" : "Reject deployment"}
          body={
            confirm === "abort"
              ? "Stop this deployment now? Steps already done stay done; copies of the new release may be left running beside the old one."
              : "Reject this deployment? It stops at the approval gate and the current release keeps serving."
          }
          confirmLabel={confirm === "abort" ? "Abort" : "Reject"}
          busy={control.isPending}
          onConfirm={() => run(confirm)}
        />
      )}
    </Drawer>
  );
}
