import type { ProxyOptions } from "../../api/ingress";
import { Field, Input } from "../ui";
import { Check } from "./EndpointParts";

/** How a route hands requests to its targets. `prefix`: the path of a prefix rule, which can be stripped. */
export function ProxyFields({
  value: p,
  onChange,
  websockets,
  onWebsockets,
  prefix,
}: {
  value: ProxyOptions;
  onChange: (p: ProxyOptions) => void;
  websockets: boolean;
  onWebsockets: (on: boolean) => void;
  prefix?: string;
}) {
  const setP = (x: Partial<ProxyOptions>) => onChange({ ...p, ...x });
  const canStrip = !!prefix && prefix.endsWith("/");

  return (
    <>
      <div className="grid gap-x-4 gap-y-1.5 sm:grid-cols-2">
        <Check checked={p.preserve_host} onChange={(preserve_host) => setP({ preserve_host })} hint="Send the client's Host header upstream (off: the target's address).">
          Preserve Host
        </Check>
        <Check
          checked={p.strip_prefix}
          disabled={!canStrip}
          onChange={(strip_prefix) => setP({ strip_prefix })}
          hint={canStrip ? `Upstream sees /x instead of ${prefix}x.` : "Only for prefix rules whose path ends in /."}
        >
          Strip prefix
        </Check>
        <Check checked={websockets} onChange={onWebsockets}>
          WebSockets
        </Check>
        <Check checked={p.buffering} onChange={(buffering) => setP({ buffering })} hint="Off for streaming responses (server-sent events).">
          Buffering
        </Check>
        <Check
          checked={p.request_buffering ?? true}
          onChange={(on) => setP({ request_buffering: on ? undefined : false })}
          hint="The app gets a request when all of it has arrived. Off for large uploads and object storage."
        >
          Read the whole request first
        </Check>
      </div>
      <div className="grid gap-3 sm:grid-cols-3">
        <Field label="Read timeout (s)" hint="Waiting for the answer.">
          <Input type="number" min={1} max={3600} value={p.read_timeout_s} onChange={(e) => setP({ read_timeout_s: Number(e.target.value) })} />
        </Field>
        <Field label="Send timeout (s)" hint="Handing the request over. Empty: 60.">
          <Input
            type="number"
            min={1}
            max={3600}
            placeholder="60"
            value={p.send_timeout_s ?? ""}
            onChange={(e) => setP({ send_timeout_s: e.target.value === "" ? undefined : Number(e.target.value) })}
          />
        </Field>
        <Field label="Connect timeout (s)">
          <Input type="number" min={1} max={300} value={p.connect_timeout_s} onChange={(e) => setP({ connect_timeout_s: Number(e.target.value) })} />
        </Field>
      </div>
    </>
  );
}
