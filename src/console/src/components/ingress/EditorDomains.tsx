import { Plus, Trash2 } from "lucide-react";
import { useState } from "react";

import type { SiteSpec } from "../../api/ingress";
import { Badge, Button, Field, Input, TextArea } from "../ui";
import { type EndpointForm, lines } from "./endpointForm";
import { Check, SectionHead } from "./EndpointParts";

/** Domains: the names the endpoint answers, its ports and unknown names. */
export function DomainsSection({
  f,
  setSpec,
}: {
  f: EndpointForm;
  setSpec: (p: Partial<SiteSpec>) => void;
}) {
  const [v, setV] = useState({ adding: "", selected: [] as string[] });
  const domains = f.spec.domains;
  const acme = f.spec.tls === "acme";
  const add = () => {
    const next = [
      ...domains,
      ...lines(v.adding)
        .map((d) => d.toLowerCase())
        .filter((d) => !domains.includes(d)),
    ];
    setSpec({ domains: [...new Set(next)] });
    setV({ ...v, adding: "" });
  };
  return (
    <div className="space-y-4">
      <section>
        <SectionHead
          title={`Domains (${domains.length})`}
          hint="The first is the primary. Point each one's DNS at the edges."
          actions={
            <Button
              type="button"
              variant="danger"
              disabled={!v.selected.length}
              onClick={() => (
                setSpec({
                  domains: domains.filter((d) => !v.selected.includes(d)),
                }),
                setV({ ...v, selected: [] })
              )}
            >
              <Trash2 className="size-4" /> Delete selected
            </Button>
          }
        />
        {domains.length === 0 ? (
          <p className="text-xs text-warn">
            No domains: add at least one below.
          </p>
        ) : (
          <ul className="divide-y divide-line rounded-md border border-line">
            {domains.map((d, i) => (
              <li key={d} className="flex min-w-0 items-center gap-2 px-2 py-1">
                <input
                  type="checkbox"
                  aria-label={`Select ${d}`}
                  checked={v.selected.includes(d)}
                  onChange={(e) =>
                    setV({
                      ...v,
                      selected: e.target.checked
                        ? [...v.selected, d]
                        : v.selected.filter((x) => x !== d),
                    })
                  }
                />
                <span
                  className="min-w-0 flex-1 truncate font-mono text-xs select-text"
                  title={d}
                >
                  {d}
                </span>
                {i === 0 ? (
                  <Badge tone="accent">primary</Badge>
                ) : (
                  <button
                    type="button"
                    className="text-2xs text-muted hover:text-accent"
                    onClick={() =>
                      setSpec({
                        domains: [d, ...domains.filter((x) => x !== d)],
                      })
                    }
                  >
                    make primary
                  </button>
                )}
                {d.includes("*") && (
                  <Badge tone={acme ? "bad" : "muted"}>wildcard</Badge>
                )}
              </li>
            ))}
          </ul>
        )}
        <div className="mt-2 flex items-end gap-2">
          <div className="min-w-0 flex-1">
            <Field
              label="Add domains"
              hint={
                acme
                  ? "One per line. Wildcards (*.example.com) need an uploaded certificate, not Let's Encrypt."
                  : "One per line. Wildcards (*.example.com) are allowed with an uploaded certificate."
              }
            >
              <TextArea
                rows={2}
                className="font-mono text-xs"
                value={v.adding}
                onChange={(e) => setV({ ...v, adding: e.target.value })}
                placeholder="www.example.com"
              />
            </Field>
          </div>
          <Button type="button" disabled={!v.adding.trim()} onClick={add}>
            <Plus className="size-4" /> Add
          </Button>
        </div>
      </section>
      <section>
        <SectionHead title="Ports" hint="Where Nginx listens on the edges." />
        <div className="grid gap-3 sm:grid-cols-2">
          <Field
            label="HTTP port"
            hint={
              acme && (f.spec.http_port ?? 80) !== 80
                ? "Let's Encrypt validates on port 80; keep 80 while it is in use."
                : "Default 80."
            }
          >
            <Input
              type="number"
              min={1}
              max={65535}
              value={f.spec.http_port ?? 80}
              onChange={(e) =>
                setSpec({ http_port: Number(e.target.value) || 80 })
              }
            />
          </Field>
          <Field label="HTTPS port" hint="Default 443.">
            <Input
              type="number"
              min={1}
              max={65535}
              value={f.spec.https_port ?? 443}
              onChange={(e) =>
                setSpec({ https_port: Number(e.target.value) || 443 })
              }
            />
          </Field>
        </div>
      </section>
      <section>
        <SectionHead title="Unknown names" />
        <Check
          checked={f.spec.default_site ?? false}
          onChange={(on) => setSpec({ default_site: on || undefined })}
          hint="Also serves names no endpoint has, and the bare address. Other names are refused otherwise. Only one endpoint per node and port can do this."
        >
          Answer unknown names
        </Check>
      </section>
    </div>
  );
}
