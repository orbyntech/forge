import { Loader2 } from "lucide-react";

import { type Site, type SiteSpec, useSiteRun } from "../../api/ingress";
import { errorText, useToast } from "../../app/toast";
import { Button, Field, Input } from "../ui";
import { type EndpointForm, lines } from "./endpointForm";
import { Check, SectionHead } from "./EndpointParts";

/** Performance: the cache on each edge and compression. */
export function PerformanceSection({
  f,
  setSpec,
  site,
  dirty,
}: {
  f: EndpointForm;
  setSpec: (p: Partial<SiteSpec>) => void;
  site: Site;
  dirty: boolean;
}) {
  const toast = useToast();
  const run = useSiteRun();
  const c = f.spec.cache;
  const g = f.spec.gzip;
  const savedCache = !!site.config.spec.cache;
  return (
    <div className="space-y-5">
      <section>
        <SectionHead
          title="Cache"
          hint="Nginx keeps copies of upstream responses on each edge."
          actions={
            <Button
              type="button"
              disabled={!savedCache || run.isPending}
              title={
                savedCache
                  ? "Empty this endpoint's cache on every edge"
                  : "Save with the cache on (and Apply) first"
              }
              onClick={() =>
                run.mutate(
                  { id: site.id, action: "cache/clear" },
                  {
                    onSuccess: (r) => {
                      const bad = (r.edges ?? []).filter(
                        (e) => e.result?.status !== "succeeded",
                      );
                      toast(
                        bad.length
                          ? `Clearing failed on ${bad.length} edge${bad.length === 1 ? "" : "s"}: ${bad[0]?.result?.error ?? ""}`
                          : "Cache cleared on every edge",
                        bad.length ? "error" : "ok",
                      );
                    },
                    onError: (e) => toast(errorText(e), "error"),
                  },
                )
              }
            >
              {run.isPending && <Loader2 className="size-4 animate-spin" />}{" "}
              Clear cache
            </Button>
          }
        />
        <Check
          checked={!!c}
          onChange={(on) =>
            setSpec({
              cache: on
                ? {
                    key: "$scheme$host$request_uri",
                    extensions: [],
                    ttl_minutes: 60,
                    ignore_headers: false,
                    max_size_mb: 256,
                  }
                : undefined,
            })
          }
        >
          Cache responses
        </Check>
        {c && (
          <div className="mt-2 grid gap-3 sm:grid-cols-2">
            <Field label="Cache key">
              <Input
                className="font-mono text-xs"
                value={c.key}
                onChange={(e) =>
                  setSpec({ cache: { ...c, key: e.target.value } })
                }
              />
            </Field>
            <Field
              label="File extensions"
              hint="Comma separated; empty caches every cacheable response."
            >
              <Input
                className="font-mono text-xs"
                value={c.extensions.join(", ")}
                placeholder="css, js, png, jpg, svg, woff2"
                onChange={(e) =>
                  setSpec({
                    cache: { ...c, extensions: lines(e.target.value) },
                  })
                }
              />
            </Field>
            <Field label="Keep for (minutes)">
              <Input
                type="number"
                min={1}
                value={c.ttl_minutes}
                onChange={(e) =>
                  setSpec({
                    cache: { ...c, ttl_minutes: Number(e.target.value) },
                  })
                }
              />
            </Field>
            <Field label="Max size (MiB per edge)">
              <Input
                type="number"
                min={1}
                value={c.max_size_mb}
                onChange={(e) =>
                  setSpec({
                    cache: { ...c, max_size_mb: Number(e.target.value) },
                  })
                }
              />
            </Field>
            <Check
              checked={c.ignore_headers}
              onChange={(ignore_headers) =>
                setSpec({ cache: { ...c, ignore_headers } })
              }
              hint="Cache even when the upstream says not to (Cache-Control, Expires, Set-Cookie)."
            >
              Ignore upstream cache headers
            </Check>
          </div>
        )}
        {dirty && savedCache !== !!c && (
          <p className="mt-1 text-2xs text-faint">
            Takes effect after Save and Apply.
          </p>
        )}
      </section>
      <section>
        <SectionHead
          title="Compression"
          hint="gzip text responses on the edge."
        />
        <Check
          checked={!!g}
          onChange={(on) =>
            setSpec({
              gzip: on
                ? {
                    level: 5,
                    types: [
                      "text/css",
                      "application/javascript",
                      "application/json",
                      "image/svg+xml",
                    ],
                  }
                : undefined,
            })
          }
        >
          gzip
        </Check>
        {g && (
          <div className="mt-2 grid gap-3 sm:grid-cols-[120px_1fr]">
            <Field label="Level (1-9)">
              <Input
                type="number"
                min={1}
                max={9}
                value={g.level}
                onChange={(e) =>
                  setSpec({
                    gzip: {
                      ...g,
                      level: Math.min(
                        9,
                        Math.max(1, Number(e.target.value) || 1),
                      ),
                    },
                  })
                }
              />
            </Field>
            <Field label="MIME types" hint="text/html is always compressed.">
              <Input
                className="font-mono text-xs"
                value={g.types.join(", ")}
                onChange={(e) =>
                  setSpec({ gzip: { ...g, types: lines(e.target.value) } })
                }
              />
            </Field>
          </div>
        )}
      </section>
    </div>
  );
}
