import { Plus, X } from "lucide-react";

import type { SiteSpec } from "../../api/ingress";
import { Button, Field, IconButton, Input, SecretInput } from "../ui";
import { AddressField } from "./AddressField";
import { SecurityHeadersFields } from "./EditorHeaders";
import { type EndpointForm, type FormUser, lines, newKey } from "./endpointForm";
import { Check, SectionHead } from "./EndpointParts";

/** Access: who may reach the endpoint, its limits and what it adds to answers. */
export function AccessSection({
  f,
  set,
  setSpec,
}: {
  f: EndpointForm;
  set: (p: Partial<EndpointForm>) => void;
  setSpec: (p: Partial<SiteSpec>) => void;
}) {
  const a = f.spec.access ?? { deny: [], allow: [] };
  const setA = (p: Partial<typeof a>) => setSpec({ access: { ...a, ...p } });
  const ba = a.basic_auth;
  const hl = a.hotlink;
  const setUser = (k: string, p: Partial<FormUser>) =>
    set({ users: f.users.map((u) => (u._k === k ? { ...u, ...p } : u)) });
  return (
    <div className="space-y-5">
      <section>
        <SectionHead
          title="IP access"
          hint="IPs or CIDRs, one per line. Deny is checked first; with an allow list, everyone else is refused. Allow private for your own network only. A path rule can have its own addresses."
        />
        <div className="grid gap-3 sm:grid-cols-2">
          <AddressField label="Deny" value={a.deny} onChange={(deny) => setA({ deny })} placeholder="192.0.2.10" />
          <AddressField label="Allow only" value={a.allow} onChange={(allow) => setA({ allow })} placeholder="198.51.100.0/24" />
        </div>
      </section>
      <section>
        <SectionHead
          title="Basic authentication"
          hint="Forge stores password hashes only; it can't show existing passwords."
          actions={
            ba && (
              <Button
                type="button"
                onClick={() =>
                  set({
                    users: [
                      ...f.users,
                      { _k: newKey(), user: "", password: "", saved: false },
                    ],
                  })
                }
              >
                <Plus className="size-4" /> Add user
              </Button>
            )
          }
        />
        <Check
          checked={!!ba}
          onChange={(on) =>
            setA({
              basic_auth: on ? { realm: "Restricted", users: [] } : undefined,
            })
          }
        >
          Require a user name and password
        </Check>
        {ba && (
          <div className="mt-2 space-y-2">
            <Field label="Realm">
              <Input
                value={ba.realm}
                onChange={(e) =>
                  setA({ basic_auth: { ...ba, realm: e.target.value } })
                }
              />
            </Field>
            {f.users.length === 0 && (
              <p className="text-xs text-warn">
                Add at least one user, or nobody can get in.
              </p>
            )}
            {f.users.map((u) => (
              <div key={u._k} className="flex items-center gap-2">
                <Input
                  aria-label="User name"
                  className="w-44 font-mono text-xs"
                  value={u.user}
                  disabled={u.saved}
                  title={
                    u.saved
                      ? "Saved users can't be renamed; remove and add one"
                      : undefined
                  }
                  onChange={(e) => setUser(u._k, { user: e.target.value })}
                  placeholder="user"
                />
                <SecretInput
                  aria-label={`Password for ${u.user || "new user"}`}
                  className="min-w-0 flex-1 text-xs"
                  value={u.password}
                  onChange={(e) => setUser(u._k, { password: e.target.value })}
                  placeholder={u.saved ? "unchanged" : "password (required)"}
                />
                <IconButton
                  label={`Remove ${u.user || "user"}`}
                  onClick={() =>
                    set({ users: f.users.filter((x) => x._k !== u._k) })
                  }
                >
                  <X className="size-4" />
                </IconButton>
              </div>
            ))}
          </div>
        )}
      </section>
      <section>
        <SectionHead title="Limits" />
        <div className="grid gap-3 sm:grid-cols-3">
          <Field label="Rate limit (req/s per IP)" hint="0 = off.">
            <Input
              type="number"
              min={0}
              max={10000}
              value={f.spec.rate_limit}
              onChange={(e) => setSpec({ rate_limit: Number(e.target.value) })}
            />
          </Field>
          <Field label="Burst" hint="Extra requests queued above the rate.">
            <Input
              type="number"
              min={0}
              disabled={!f.spec.rate_limit}
              value={f.spec.rate_burst ?? 0}
              onChange={(e) => setSpec({ rate_burst: Number(e.target.value) })}
            />
          </Field>
          <Field label="Max request body (MB)">
            <Input
              type="number"
              min={1}
              max={10240}
              value={f.spec.max_body_mb}
              onChange={(e) => setSpec({ max_body_mb: Number(e.target.value) })}
            />
          </Field>
        </div>
        <div className="mt-2">
          <Check
            checked={f.spec.ignore_invalid_headers ?? true}
            onChange={(on) => setSpec({ ignore_invalid_headers: on ? undefined : false })}
            hint="Request headers with dots or unusual characters do not reach the app. Turn this off for apps that need them, such as object storage."
          >
            Drop unusual request headers
          </Check>
        </div>
      </section>
      <SecurityHeadersFields value={f.spec.headers} onChange={(headers) => setSpec({ headers })} />
      <section>
        <SectionHead
          title="Hotlink protection"
          hint="Refuse these files when another site embeds them."
        />
        <Check
          checked={!!hl}
          onChange={(on) =>
            setA({
              hotlink: on
                ? {
                    referers: [],
                    extensions: [
                      "jpg",
                      "jpeg",
                      "png",
                      "gif",
                      "webp",
                      "svg",
                      "mp4",
                    ],
                  }
                : undefined,
            })
          }
        >
          Protect files from hotlinking
        </Check>
        {hl && (
          <div className="mt-2 grid gap-3 sm:grid-cols-2">
            <Field label="Extensions">
              <Input
                className="font-mono text-xs"
                value={hl.extensions.join(", ")}
                onChange={(e) =>
                  setA({
                    hotlink: { ...hl, extensions: lines(e.target.value) },
                  })
                }
              />
            </Field>
            <Field
              label="Also allowed referers"
              hint="This endpoint's own domains are always allowed."
            >
              <Input
                className="font-mono text-xs"
                value={hl.referers.join(", ")}
                placeholder="partner.example.com"
                onChange={(e) =>
                  setA({ hotlink: { ...hl, referers: lines(e.target.value) } })
                }
              />
            </Field>
          </div>
        )}
      </section>
    </div>
  );
}
