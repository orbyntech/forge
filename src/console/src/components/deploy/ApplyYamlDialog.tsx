// Plan a deployment document, review what happens, then apply it.
import { Loader2 } from "lucide-react";
import { useState } from "react";

import { ApiError } from "../../api/client";
import { useApplyYaml, usePlanYaml, type PlanView } from "../../api/deployments";
import { errorText, useToast } from "../../app/toast";
import { CodeField } from "../CodeField";
import { Badge, Button, Confirm, ErrorNote, Modal } from "../ui";

const Num = ({ children }: { children: React.ReactNode }) => <span className="font-mono text-2xs tabular-nums">{children}</span>;

export function ApplyYamlDialog({ swarm, onClose, onStarted }: { swarm: boolean; onClose: () => void; onStarted: (deploymentId: string) => void }) {
  const toast = useToast();
  const [yaml, setYaml] = useState("");
  const plan = usePlanYaml();
  const apply = useApplyYaml();
  // A plan only counts for the text it was made from.
  const [planned, setPlanned] = useState<{ yaml: string; view: PlanView }>();
  const current = planned && planned.yaml === yaml ? planned.view : undefined;

  const doPlan = () => plan.mutate({ yaml }, { onSuccess: (view) => setPlanned({ yaml, view }) });
  const [warning, setWarning] = useState<string>();
  const doApply = (allow_name_change = false) =>
    apply.mutate(
      { yaml, allow_name_change },
      {
        onSuccess: (r) => {
          toast(`Deployment of release ${r.deployment.release_number || "—"} started`);
          onStarted(r.deployment.id);
        },
        onError: (e) => {
          if (e instanceof ApiError && e.code === "container_name_in_use") setWarning(e.message);
          else toast(errorText(e), "error");
        },
      },
    );

  return (
    <Modal open onOpenChange={(o) => !o && onClose()} title="Apply YAML" description="Plan a deployment spec, review what happens, then apply it." width={760}>
      <CodeField aria-label="Deployment YAML" lang="yaml" minLines={14} maxLines={40} value={yaml} onChange={setYaml} placeholder={"apiVersion: forge/v1\nkind: Deployment\nmetadata:\n  name: …\n  environment: …"} />
      {plan.isError && <ErrorNote error={errorText(plan.error)} />}
      {current && <PlanSummary p={current} swarm={swarm} />}
      <div className="mt-4 flex justify-end gap-2">
        <Button onClick={onClose}>Cancel</Button>
        <Button disabled={!yaml.trim() || plan.isPending} onClick={doPlan}>
          {plan.isPending && <Loader2 className="size-4 animate-spin" />} Plan
        </Button>
        <Button variant="primary" disabled={!current || apply.isPending} title={current ? undefined : "Plan the current text first"} onClick={() => doApply()}>
          {apply.isPending && <Loader2 className="size-4 animate-spin" />} Apply
        </Button>
      </div>
      {warning && <Confirm open onOpenChange={(o) => !o && setWarning(undefined)} title="Other services use this container name" body={warning} confirmLabel="Apply anyway" busy={apply.isPending} onConfirm={() => doApply(true)} />}
    </Modal>
  );
}

function PlanSummary({ p, swarm }: { p: PlanView; swarm: boolean }) {
  return (
    <div className="mt-3 space-y-2 rounded-md border border-line p-3 text-sm-dense">
      <div className="flex flex-wrap items-center gap-x-3 gap-y-1 text-xs">
        <span>
          <span className="text-muted">Service</span> {p.service || "—"}
          {p.creates_service && (
            <>
              {" "}
              <Badge tone="accent">new</Badge>
            </>
          )}
        </span>
        <span>
          <span className="text-muted">Environment</span> {p.environment || "—"}
        </span>
        <span>
          <span className="text-muted">Release</span> <Num>#{p.release || "—"}</Num>
        </span>
        <span>
          <span className="text-muted">Strategy</span> {p.strategy || "—"}
        </span>
        <span>
          <span className="text-muted">Downtime</span> {p.downtime ? <Badge tone="warn">yes</Badge> : <Badge tone="ok">no</Badge>}
        </span>
      </div>
      <div className="min-w-0 truncate font-mono text-2xs" title={p.artifact}>
        {p.artifact || "—"}
      </div>
      <div className="text-xs">
        <span className="text-muted">Nodes</span> {p.nodes.length ? p.nodes.join(", ") : swarm ? <span className="text-muted">placed by Docker Swarm</span> : "—"}
        {p.added_nodes.length > 0 && <span className="text-ok"> · +{p.added_nodes.join(", ")}</span>}
        {p.removed_nodes.length > 0 && <span className="text-bad"> · −{p.removed_nodes.join(", ")}</span>}
      </div>
      <div>
        <div className="mb-1 text-xs font-medium text-muted">What happens</div>
        <ol className="list-decimal space-y-0.5 pl-5 text-xs">
          {p.steps.length === 0 && <li className="list-none text-faint">—</li>}
          {p.steps.map((s, i) => (
            <li key={i}>{s}</li>
          ))}
        </ol>
      </div>
      {p.notes.length > 0 && (
        <ul className="space-y-0.5 rounded bg-warn-soft px-3 py-2 text-xs text-warn">
          {p.notes.map((n, i) => (
            <li key={i}>{n}</li>
          ))}
        </ul>
      )}
    </div>
  );
}
