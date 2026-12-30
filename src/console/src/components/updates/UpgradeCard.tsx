import { ArrowRight, CircleArrowUp, HardDrive, Loader2, Lock, Server, TriangleAlert, Waypoints } from "lucide-react";
import { useState, type ReactNode } from "react";

import { useAgentVersions } from "../../api/agentUpdates";
import type { ForgeRelease } from "../../api/hooks";
import { Button, Field, Input, Select, Switch } from "../ui";
import { Card } from "../ui/forge";
import { clampBatch } from "./batch";

const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;

/** An update as chosen on the card, to be confirmed. */
export interface UpdatePlan {
  release: ForgeRelease;
  follow: boolean;
  batch: number;
  linuxCount: number;
}

/** Picks the release, says what an update touches, and starts it. */
export function UpgradeCard({
  current,
  newer,
  target,
  onPick,
  blocked,
  busy,
  protectedNodes,
  onApply,
}: {
  current: string;
  newer: ForgeRelease[];
  target: ForgeRelease;
  onPick: (version: string) => void;
  /** Why this session cannot update now; `null`: it can. */
  blocked: string | null;
  busy: boolean;
  /** Nodes of protected environments that a rollout reaches, by name. */
  protectedNodes: string[];
  /** Asks to confirm the update; the page owns the dialog, which must outlive this card. */
  onApply: (plan: UpdatePlan) => void;
}) {
  const agents = useAgentVersions();
  const [follow, setFollow] = useState(true);
  const [batchText, setBatchText] = useState("1");
  const batch = clampBatch(Number(batchText));

  const nodes = agents.data?.nodes ?? [];
  // Not `updatable`: that is about the version on offer now, not this release.
  const linux = nodes.filter((n) => n.os.toLowerCase() === "linux");
  const online = linux.filter((n) => n.status === "online").length;
  const offline = linux.length - online;
  const manual = nodes.length - linux.length;

  return (
    <Card title="This update" sub="What it touches, and in which order.">
      <div className="space-y-4">
        {newer.length > 1 ? (
          <Field label="Update to">
            <Select value={target.version} onChange={(e) => onPick(e.target.value)}>
              {newer.map((r, i) => (
                <option key={r.version} value={r.version}>
                  {r.version}
                  {i === 0 ? " (latest)" : ""}
                </option>
              ))}
            </Select>
          </Field>
        ) : (
          <div className="flex items-center gap-2 text-sm-dense">
            <span className="mono muted">{current || "—"}</span>
            <ArrowRight className="size-3.5 shrink-0 text-faint" />
            <span className="mono font-semibold">{target.version}</span>
          </div>
        )}

        <ul className="upd-steps">
          <Step icon={<Server className="i" />} title="This server">
            Forge and its helper programs. The console is offline for a few seconds; services keep running.
          </Step>
          <Step icon={<HardDrive className="i" />} title="Agent downloads">
            Nodes you add or update afterwards get the new agent.
          </Step>
          <Step icon={<Waypoints className="i" />} title="Agents on your nodes">
            {follow
              ? !agents.data
                ? agents.isError
                  ? "Online Linux nodes, in batches. Their list could not be read."
                  : "Online Linux nodes, in batches."
                : online
                ? `${plural(online, "online Linux node")}, ${batch} at a time. The first batch is the test.${offline ? ` ${offline} offline: skipped.` : ""}`
                : "No Linux node is online, so no agent is updated."
              : "Stay on their version until you update them below."}
          </Step>
          {follow && protectedNodes.length > 0 && (
            <Step icon={<Lock className="i" />} title="Protected environments are included" warn>
              The agents on {protectedNodes.join(", ")} are updated too. Turn the switch off to leave all agents as they are.
            </Step>
          )}
          {manual > 0 && (
            <Step icon={<TriangleAlert className="i" />} title={plural(manual, "node")} warn>
              Cannot update {manual === 1 ? "its agent" : "their agents"} from here; see the list below.
            </Step>
          )}
        </ul>

        <div className="flex min-h-9 flex-wrap items-center gap-x-4 gap-y-2">
          <Switch checked={follow} onChange={setFollow} label="Update agents after the server" />
          {follow && (
            <label className="inline-flex items-center gap-2 text-xs text-muted">
              Batch size
              <Input type="number" min={1} max={100} value={batchText} onChange={(e) => setBatchText(e.target.value)} onBlur={() => setBatchText(String(batch))} className="w-16" />
            </label>
          )}
        </div>

        <Button variant="primary" className="w-full" disabled={blocked !== null} title={blocked ?? undefined} onClick={() => onApply({ release: target, follow, batch, linuxCount: online })}>
          {busy ? <Loader2 className="size-4 animate-spin" /> : <CircleArrowUp className="size-4" />} Update to {target.version}
        </Button>
      </div>
    </Card>
  );
}

function Step({ icon, title, warn, children }: { icon: ReactNode; title: string; warn?: boolean; children: ReactNode }) {
  return (
    <li className={warn ? "warn" : undefined}>
      <span className="hd-ic">{icon}</span>
      <div className="min-w-0">
        <b>{title}</b>
        <div className="sm muted">{children}</div>
      </div>
    </li>
  );
}
