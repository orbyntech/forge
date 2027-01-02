// One endpoint of a path rule in the route drawer: a Forge service, a node or
// a raw address, and the port traffic goes to.
import { ArrowRight, X } from "lucide-react";

import { useAllEnvironments } from "../../api/hooks";
import type { Target } from "../../api/ingress";
import type { Service } from "../../api/types";
import { Select } from "../ui";
import { appPort, portProblem } from "./TargetEditor";
import type { Member } from "./types";

const valueOf = (t: Target) => (t.kind === "app" ? `app:${t.service_id}` : t.kind === "node" ? `node:${t.server_id}` : t.kind === "swarm" ? `swarm:${t.cluster_id}` : "ext");

/** The target behind the picked option, with the port the service publishes. */
function pick(t: Target, value: string, apps: Service[]): Target {
  if (value === "ext") return { kind: "external", address: t.kind === "external" ? t.address : "" };
  const [kind, id = ""] = value.split(":");
  if (kind === "app") return { kind: "app", service_id: id, port: appPort(apps.find((a) => a.id === id)) };
  if (kind === "node") return { kind: "node", server_id: id, port: "port" in t && t.port ? t.port : 8080 };
  return t;
}

export function RouteTarget({ t, apps, members, onChange, onRemove }: { t: Target; apps: Service[]; members: Member[]; onChange: (t: Target) => void; /** Missing for the only endpoint: a path rule needs one. */ onRemove?: () => void }) {
  const envs = useAllEnvironments().data ?? [];
  const byEnv = new Map<string, Service[]>();
  for (const a of apps) byEnv.set(a.environment_id, [...(byEnv.get(a.environment_id) ?? []), a]);
  const service = t.kind === "app" ? apps.find((a) => a.id === t.service_id) : undefined;
  const wrongPort = t.kind === "app" ? portProblem(service, t.port) : undefined;

  return (
    <>
      <div className="uprow">
        <ArrowRight className="faint" />
        {t.kind === "swarm" ? (
          <span className="badge b-vio trunc" title="Swarm routing-mesh target; change it in the advanced editor">
            swarm {t.service ?? ""}
          </span>
        ) : (
          <Select aria-label="Target" value={valueOf(t)} onChange={(e) => onChange(pick(t, e.target.value, apps))}>
            {t.kind === "app" && !service && <option value={valueOf(t)}>Unknown service</option>}
            {[...byEnv.entries()].map(([env, list]) => (
              <optgroup key={env} label={envs.find((e) => e.id === env)?.name || "Services"}>
                {list.map((a) => (
                  <option key={a.id} value={`app:${a.id}`}>
                    {a.name}
                  </option>
                ))}
              </optgroup>
            ))}
            <optgroup label="Nodes">
              {members.map((m) => (
                <option key={m.id} value={`node:${m.id}`}>
                  {m.name}
                </option>
              ))}
            </optgroup>
            <option value="ext">Raw endpoint (ip:port)…</option>
          </Select>
        )}
        {t.kind === "external" ? (
          <input className="input mono" aria-label="Address (ip:port)" placeholder="192.0.2.10:8080" value={t.address} onChange={(e) => onChange({ kind: "external", address: e.target.value.trim() })} />
        ) : (
          <input className="input mono" type="number" min={1} max={65535} aria-label="Port" value={t.port || ""} onChange={(e) => onChange({ ...t, port: Number(e.target.value) })} />
        )}
        <button type="button" className="vbtn del" aria-label="Remove endpoint" title={onRemove ? "Remove endpoint" : "A path rule needs at least one endpoint"} disabled={!onRemove} onClick={onRemove}>
          <X className="i" />
        </button>
      </div>
      {wrongPort && t.kind === "app" && (
        <p role="status" className="up-warn">
          Port {t.port} is {wrongPort}
        </p>
      )}
    </>
  );
}
