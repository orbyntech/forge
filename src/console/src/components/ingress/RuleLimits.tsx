import { useState } from "react";

import type { RouteRule } from "../../api/ingress";
import { Field, Input, Select } from "../ui";
import { AddressField } from "./AddressField";

type Mode = "endpoint" | "open" | "own";

/** Who may reach one path and how often, where it differs from the endpoint. */
export function RuleLimits({ rule: r, onChange }: { rule: RouteRule; onChange: (p: Pick<RouteRule, "access" | "rate_limit" | "rate_burst">) => void }) {
  const allow = r.access?.allow ?? [];
  const deny = r.access?.deny ?? [];
  // Two empty lists mean "everybody"; the fields stay open while they are being filled in.
  const [own, setOwn] = useState(allow.length + deny.length > 0);
  const mode: Mode = !r.access ? "endpoint" : own || allow.length + deny.length > 0 ? "own" : "open";
  const pick = (m: Mode) => {
    setOwn(m === "own");
    onChange({ access: m === "endpoint" ? undefined : m === "open" ? { deny: [], allow: [] } : { deny, allow: allow.length ? allow : ["private"] } });
  };

  return (
    <div className="mt-2.5 space-y-2.5 border-t border-line pt-2.5">
      <div className="grid gap-3 sm:grid-cols-3">
        <Field label="Who may use this path" hint={mode === "open" ? "Every address. A password of the endpoint still applies." : undefined}>
          <Select value={mode} onChange={(e) => pick(e.target.value as Mode)}>
            <option value="endpoint">As the endpoint</option>
            <option value="own">Its own addresses</option>
            <option value="open">Everybody</option>
          </Select>
        </Field>
        <Field label="Rate limit (req/s per IP)" hint="Empty: as the endpoint. 0: unlimited.">
          <Input
            type="number"
            min={0}
            max={100000}
            placeholder="as the endpoint"
            value={r.rate_limit ?? ""}
            onChange={(e) => onChange({ rate_limit: e.target.value === "" ? undefined : Number(e.target.value) })}
          />
        </Field>
        <Field label="Burst" hint="Requests above the rate. 0: twice the rate.">
          <Input type="number" min={0} max={100000} disabled={!r.rate_limit} value={r.rate_burst ?? 0} onChange={(e) => onChange({ rate_burst: Number(e.target.value) || undefined })} />
        </Field>
      </div>
      {mode === "own" && (
        <>
          <div className="grid gap-3 sm:grid-cols-2">
            <AddressField label="Deny" value={deny} onChange={(v) => onChange({ access: { allow, deny: v } })} placeholder="192.0.2.10" />
            <AddressField label="Allow only" value={allow} onChange={(v) => onChange({ access: { deny, allow: v } })} placeholder="198.51.100.0/24" />
          </div>
          <p className={`text-2xs ${allow.length + deny.length ? "text-faint" : "text-warn"}`}>
            {allow.length + deny.length ? "These replace the addresses of the endpoint on this path. Write private for your own network." : "Both lists are empty, so everybody can use this path."}
          </p>
        </>
      )}
    </div>
  );
}
