import { Plus, X } from "lucide-react";

import { Button, IconButton, Input, Select } from "../ui";
import { type EndpointForm, newKey } from "./endpointForm";
import { Check, SectionHead } from "./EndpointParts";

/** Redirects of whole hosts and of single paths. */
export function RedirectsSection({
  f,
  set,
}: {
  f: EndpointForm;
  set: (p: Partial<EndpointForm>) => void;
}) {
  const setR = (k: string, p: Partial<EndpointForm["redirects"][number]>) =>
    set({
      redirects: f.redirects.map((r) => (r._k === k ? { ...r, ...p } : r)),
    });
  return (
    <section>
      <SectionHead
        title={`Redirects (${f.redirects.length})`}
        hint="From one of this endpoint's domains (whole host) or a /path, to a URL."
        actions={
          <Button
            type="button"
            onClick={() =>
              set({
                redirects: [
                  ...f.redirects,
                  {
                    _k: newKey(),
                    from: "",
                    to: "",
                    code: 301,
                    keep_path: true,
                  },
                ],
              })
            }
          >
            <Plus className="size-4" /> Add redirect
          </Button>
        }
      />
      {f.redirects.length === 0 ? (
        <p className="text-xs text-faint">No redirects.</p>
      ) : (
        <div className="space-y-1.5">
          <datalist id="endpoint-domains">
            {f.spec.domains.map((d) => (
              <option key={d} value={d} />
            ))}
          </datalist>
          {f.redirects.map((r) => (
            <div
              key={r._k}
              className="flex flex-wrap items-center gap-2 sm:flex-nowrap"
            >
              <Input
                aria-label="From"
                list="endpoint-domains"
                className="w-48 font-mono text-xs"
                value={r.from}
                placeholder="old.example.com or /old"
                onChange={(e) => setR(r._k, { from: e.target.value })}
              />
              <span aria-hidden className="text-faint">
                →
              </span>
              <Input
                aria-label="To"
                className="min-w-0 flex-1 font-mono text-xs"
                value={r.to}
                placeholder="https://example.com/new"
                onChange={(e) => setR(r._k, { to: e.target.value })}
              />
              <div className="w-20">
                <Select
                  aria-label="Code"
                  value={r.code}
                  onChange={(e) => setR(r._k, { code: Number(e.target.value) })}
                >
                  {[301, 302, 307, 308].map((c) => (
                    <option key={c} value={c}>
                      {c}
                    </option>
                  ))}
                </Select>
              </div>
              <Check
                checked={r.keep_path}
                onChange={(keep_path) => setR(r._k, { keep_path })}
              >
                keep path
              </Check>
              <IconButton
                label="Remove redirect"
                onClick={() =>
                  set({ redirects: f.redirects.filter((x) => x._k !== r._k) })
                }
              >
                <X className="size-4" />
              </IconButton>
            </div>
          ))}
        </div>
      )}
    </section>
  );
}
