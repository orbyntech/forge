import { Link } from "@tanstack/react-router";
import { Eye, EyeOff, KeyRound, Loader2 } from "lucide-react";
import { useEffect, useState } from "react";

import { ApiError } from "../../api/client";
import { useCanRevealEnv, useContainerInspect } from "../../api/hooks";
import { errorText, useToast } from "../../app/toast";
import { CopyIcon } from "../ui";
import { DataTable, type Column } from "../ui/datatable";
import { FEmpty, Hint, Pill } from "../ui/forge";
import type { ContainerOwner } from "./owner";

function revealError(e: unknown): string {
  if (e instanceof ApiError && e.status === 403) return "You are not allowed to reveal environment values (container.inspect_env).";
  if (e instanceof ApiError && e.status === 409) return "The node's agent is too old to reveal values; update the agent.";
  return errorText(e);
}

/**
 * Variable names from `inspect`; one button reveals every value at once. The
 * tab unmounts when another one is chosen, so revealed values go with it; the
 * reveal query has `gcTime: 0`, so nothing stays in the cache.
 */
export function ContainerEnvironment({ nodeId, containerId, names, owner }: { nodeId: string; containerId: string; names: string[]; owner: ContainerOwner }) {
  const toast = useToast();
  const canReveal = useCanRevealEnv();
  const [reveal, setReveal] = useState(false);
  const revealed = useContainerInspect(nodeId, containerId, { reveal: true, enabled: reveal });
  const failure = !reveal ? undefined : revealed.data?.status === "failed" ? (revealed.data.error ?? "Revealing the values failed") : revealed.isError ? revealed.error : undefined;

  // Report a failed reveal once, then drop back to masked.
  useEffect(() => {
    if (failure === undefined) return;
    toast(revealError(failure), "error");
    setReveal(false);
  }, [failure, toast]);

  const sealed = new Set((owner?.kind === "app" ? (owner.app.env ?? []) : []).filter((e) => e?.secret).map((e) => e.key));
  const values = new Map((revealed.data?.result?.env ?? []).map((e) => [e.key, e.value]));
  const have = reveal && revealed.data?.status === "succeeded";
  const loading = reveal && revealed.isFetching;
  const deny = canReveal === false ? "Needs container.inspect_env (platform admin, workspace admin or operator)" : undefined;
  const stackId = owner?.kind === "stack" ? owner.id : owner?.stackId;

  const value = (k: string) => {
    if (sealed.has(k)) return <Pill title="A secret sealed by Forge for this service; it is never shown here">sealed</Pill>;
    if (!have) return <span className="mono faint" aria-label="hidden value">••••••••</span>;
    const v = values.get(k);
    if (v === undefined) return <span className="faint" title="The node did not return this value">—</span>;
    return <span className="mono sm ct-wrap select-text">{v || <span className="faint">(empty)</span>}</span>;
  };
  const columns: Column<string>[] = [
    { id: "name", header: "Name", cell: (k) => <span className="mono nm ct-wrap">{k}</span>, sort: (k) => k },
    { id: "value", header: "Value", cell: value },
    {
      id: "copy",
      header: "",
      label: "Copy",
      width: "48px",
      cell: (k) => {
        const v = have && !sealed.has(k) ? values.get(k) : undefined;
        return v ? <CopyIcon text={v} label={`Copy value of ${k}`} /> : null;
      },
    },
  ];

  return (
    <>
      <div className="mb ct-env">
        <Hint>
          <span className="grow">
            The values the container started with.{" "}
            {stackId ? (
              <>Change them on <Link to="/stacks/$stackId" params={{ stackId }}>its stack</Link>, then deploy. </>
            ) : owner?.kind === "app" ? (
              <>Change them on <Link to="/services/$serviceId" params={{ serviceId: owner.id }} search={{ tab: "settings" }}>{owner.name} › Settings</Link>, then deploy. </>
            ) : null}
            Revealing them needs an MFA check and is audited.
            {deny && <span className="text-warn"> {deny}.</span>}
          </span>
          <button type="button" className="btn sm" disabled={!names.length || loading || canReveal !== true} title={deny} onClick={() => setReveal(!have)}>
            {loading ? <Loader2 className="i animate-spin" /> : have ? <EyeOff className="i" /> : <Eye className="i" />}
            {have ? "Hide values" : "Reveal values"}
          </button>
        </Hint>
      </div>
      <DataTable<string>
        rows={names}
        rowKey={(k) => k}
        columns={columns}
        text={(k) => k}
        placeholder="Search names"
        noun="variables"
        pageSize={50}
        sort="name"
        quick={sealed.size ? { get: (k) => (sealed.has(k) ? "Sealed" : "Plain") } : undefined}
        empty={<FEmpty icon={<KeyRound className="i" />} title="No environment variables" />}
      />
    </>
  );
}
