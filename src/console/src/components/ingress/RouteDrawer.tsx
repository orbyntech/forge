// The route drawer of the Ingress page (design/plans/mockups/ingress.html,
// "Route drawer"): hostname, TLS and the HTTP → HTTPS redirect, then one card
// per path rule. Card 1 is the endpoint's default route (`/`); the others are
// its path rules. Each card has its endpoints (target and port), the load
// balancing and option chips. Save stores the endpoint and applies it to the
// edges (Nginx checks the config with `nginx -t`, then reloads without
// dropping connections). Everything else (access rules, cache, redirects,
// custom config, DNS) stays in the full editor, linked from the footer.
import { Link, useNavigate } from "@tanstack/react-router";
import { ArrowRight, Check, Link2, Loader2, Plus, Settings2, Trash2, X } from "lucide-react";
import { useState } from "react";

import { useAllEnvironments, useServers } from "../../api/hooks";
import {
  type Balance,
  BALANCE_LABELS,
  type Placement,
  type ProxyOptions,
  type RouteRule,
  type RuleKind,
  type Site,
  type Target,
  type Tls,
  NAME_RE,
  defaultProxy,
  slugFromDomain,
  useCertificates,
  useCreateSite,
  useSiteRun,
  useUpdateSite,
} from "../../api/ingress";
import { nodeName } from "../../api/types";
import { errorText, useToast } from "../../app/toast";
import { Drawer, Input, Select } from "../ui";
import { Hint, InfoTip } from "../ui/forge";
import { type EndpointForm, type FormRule, blankSpec, formFromSite, formProblems, hstsSwitch, isProxyKind, lines, newKey, toBody, useClusterHsts, useTargetContext } from "./endpointForm";
import { appPort } from "./TargetEditor";
import { shortId } from "../../lib/shortId";

/** The editable part of one path card, whether it is the default route or a path rule. */
interface Card {
  path: string;
  kind: RuleKind;
  targets: Target[];
  standby: number;
  balance: Balance;
  websockets: boolean;
  proxy?: ProxyOptions;
  redirect?: RouteRule["redirect"];
  static_root?: RouteRule["static_root"];
}

type CardPatch = Partial<Omit<Card, "standby">>;

function cardOf(f: EndpointForm, i: number): Card {
  if (i < 0) {
    const s = f.spec;
    return { path: "/", kind: s.kind ?? "proxy", targets: f.targets, standby: f.standby_targets.length, balance: s.balance, websockets: s.websockets, proxy: s.proxy, redirect: s.redirect, static_root: s.static_root };
  }
  const r = f.rules[i];
  return r
    ? { path: r.path, kind: r.kind ?? "proxy", targets: r.targets ?? [], standby: (r.standby_targets ?? []).length, balance: r.balance, websockets: r.websockets, proxy: r.proxy, redirect: r.redirect, static_root: r.static_root }
    : { path: "", kind: "proxy", targets: [], standby: 0, balance: "round_robin", websockets: true };
}

function patchCard(f: EndpointForm, i: number, p: CardPatch): EndpointForm {
  if (i < 0) {
    const { targets, path: _path, ...rest } = p;
    return { ...f, spec: { ...f.spec, ...rest }, targets: targets ?? f.targets };
  }
  return { ...f, rules: f.rules.map((r, n) => (n === i ? { ...r, ...p } : r)) };
}

const blankForm = (placement: Placement): EndpointForm => ({
  spec: { ...blankSpec(), tls: "acme", proxy: defaultProxy() },
  targets: [],
  standby_targets: [],
  rules: [],
  redirects: [],
  users: [],
  placement,
  dns: null,
});

const newRule = (t: Target[]): FormRule => ({
  _k: newKey(),
  path: "",
  match_kind: "prefix",
  kind: "proxy",
  targets: t,
  standby_targets: [],
  upstreams: [],
  standby: [],
  balance: "round_robin",
  websockets: true,
  proxy: defaultProxy(),
});

const targetValue = (t: Target) => (t.kind === "app" ? `app:${t.service_id}` : t.kind === "node" ? `node:${t.server_id}` : t.kind === "swarm" ? `swarm:${t.cluster_id}` : "ext");

/** Route drawer: `site` to edit, or none for a new route served by `placement`. */
export function RouteDrawer({ site, placement, where, onClose }: { site?: Site; placement: Placement; where: string; onClose: () => void }) {
  const [f, setF] = useState<EndpointForm>(() => (site ? formFromSite(site) : blankForm(placement)));
  const [tried, setTried] = useState(false);
  const { members, apps } = useTargetContext(f.placement);
  const envs = useAllEnvironments().data ?? [];
  const nodes = useServers().data ?? [];
  const certs = useCertificates().data ?? [];
  const create = useCreateSite();
  const update = useUpdateSite();
  const run = useSiteRun();
  const toast = useToast();
  const navigate = useNavigate();
  const busy = create.isPending || update.isPending || run.isPending;

  const host = (id: string) => {
    const n = nodes.find((x) => x.id === id);
    return n ? nodeName(n) : shortId(id);
  };
  const envName = (id: string) => envs.find((e) => e.id === id)?.name ?? "";
  const byEnv = new Map<string, typeof apps>();
  for (const a of apps) byEnv.set(a.environment_id, [...(byEnv.get(a.environment_id) ?? []), a]);

  const name = site ? site.name : slugFromDomain(f.spec.domains[0] ?? "");
  const problems = [...formProblems(f), ...(!site && !NAME_RE.test(name) ? ["The first hostname must start with a letter (it names the endpoint)."] : [])];
  const cards = [-1, ...f.rules.map((_, i) => i)];
  const hsts = hstsSwitch(f.spec, useClusterHsts(f.placement));
  const set = (i: number, p: CardPatch) => setF((cur) => patchCard(cur, i, p));

  const pickTarget = (t: Target, v: string): Target => {
    if (v === "ext") return { kind: "external", address: t.kind === "external" ? t.address : "" };
    const [kind, id = ""] = v.split(":");
    if (kind === "app") return { kind: "app", service_id: id, port: appPort(apps.find((a) => a.id === id)) };
    if (kind === "node") return { kind: "node", server_id: id, port: "port" in t && t.port ? t.port : 8080 };
    return t;
  };
  const firstTarget = (): Target[] => (apps[0] ? [{ kind: "app", service_id: apps[0].id, port: appPort(apps[0]) }] : []);

  const save = () => {
    setTried(true);
    if (problems.length) return;
    const body = toBody({ ...f, spec: { ...f.spec, name } });
    const apply = (s: Site | undefined) => {
      const id = s?.id ?? site?.id;
      if (!id) return onClose();
      const edges = s?.config.edges ?? site?.config.edges ?? [];
      if (!edges.length) {
        toast("Route saved. It has no edges yet, so nothing was applied: set up the ingress for this cluster first.");
        return onClose();
      }
      run.mutate(
        { id, action: "apply" },
        {
          onSuccess: (r) => {
            const failed = (r.edges ?? []).filter((e) => e.result?.status !== "succeeded");
            if (failed.length) toast(`Saved, but applying failed on ${failed.map((x) => host(x.server_id)).join(", ")}: ${failed[0]?.result?.error ?? ""}. The previous config stays live.`, "error");
            else {
              toast(`Route saved; Nginx reloaded on ${r.edges?.length ?? 0} edge${r.edges?.length === 1 ? "" : "s"} without dropping connections`);
              onClose();
            }
          },
          onError: (e) => toast(`Saved, but applying failed: ${errorText(e)}`, "error"),
        },
      );
    };
    if (site) update.mutate({ id: site.id, body }, { onSuccess: apply, onError: (e) => toast(errorText(e), "error") });
    else create.mutate(body, { onSuccess: apply, onError: (e) => toast(errorText(e), "error") });
  };

  return (
    <Drawer
      open
      onOpenChange={(o) => !o && onClose()}
      title={site ? `Route · ${site.config.spec.domains[0] ?? site.name}` : "New route"}
      sub={`${where} · Nginx`}
      wide
      footer={
        <>
          {site && (
            <button type="button" className="btn ghost" onClick={() => void navigate({ to: "/ingress/endpoints/$siteId", params: { siteId: site.id } })} title="Access rules, cache, redirects, custom config, DNS and logs">
              <Settings2 className="i" />
              Advanced
            </button>
          )}
          <span className="grow" />
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          <button type="button" className="btn pri" disabled={busy} onClick={save} title="Saves, checks the config with nginx -t, then reloads Nginx without dropping connections">
            {busy ? <Loader2 className="i animate-spin" /> : <Check className="i" />}
            Save & reload
          </button>
        </>
      }
    >
      {f.spec.maintenance && (
        <Hint tone="warn">Maintenance is on: every request gets 503 with the maintenance page. Turn it off in the advanced editor.</Hint>
      )}
      <div className="field">
        <label htmlFor="rt-host">Hostnames</label>
        <Input
          id="rt-host"
          className="font-mono"
          placeholder="app.example.com, www.example.com"
          defaultValue={f.spec.domains.join(", ")}
          onChange={(e) => setF((c) => ({ ...c, spec: { ...c.spec, domains: lines(e.target.value) } }))}
        />
        <span className="help">{site ? `Endpoint ${site.name}.` : name ? `Saved as endpoint ${name}.` : "Separate several with commas. A wildcard needs an uploaded certificate."}</span>
      </div>
      <div className="grid g2">
        <div className="field">
          <label>TLS</label>
          <Select value={f.spec.tls} onChange={(e) => setF((c) => ({ ...c, spec: { ...c.spec, tls: e.target.value as Tls } }))}>
            <option value="acme">Automatic (Let's Encrypt)</option>
            <option value="uploaded">Uploaded certificate</option>
            <option value="off">Off (HTTP only)</option>
          </Select>
        </div>
        <div className="field">
          <label>Redirect HTTP → HTTPS</label>
          <div className="row" style={{ height: 34 }}>
            <button
              type="button"
              role="switch"
              aria-checked={f.spec.tls !== "off" && f.spec.force_https}
              aria-label="Redirect HTTP to HTTPS"
              disabled={f.spec.tls === "off"}
              title={f.spec.tls === "off" ? "Needs TLS" : undefined}
              className={`switch ${f.spec.tls !== "off" && f.spec.force_https ? "on" : ""}`}
              onClick={() => setF((c) => ({ ...c, spec: { ...c.spec, force_https: !c.spec.force_https } }))}
            />
          </div>
        </div>
      </div>
      {f.spec.tls === "acme" && (
        <div className="field">
          <label htmlFor="rt-acme">Let's Encrypt contact email</label>
          <Input id="rt-acme" type="email" placeholder="ops@example.com" value={f.spec.acme_email} onChange={(e) => setF((c) => ({ ...c, spec: { ...c.spec, acme_email: e.target.value } }))} />
        </div>
      )}
      {f.spec.tls === "uploaded" && (
        <div className="field">
          <label>Certificate</label>
          <Select value={f.spec.cert_id ?? ""} onChange={(e) => setF((c) => ({ ...c, spec: { ...c.spec, cert_id: e.target.value || undefined } }))}>
            <option value="">Choose a certificate</option>
            {certs.map((c) => (
              <option key={c.id} value={c.id}>
                {c.name} · {c.domains.join(", ")} · {c.days_left}d left
              </option>
            ))}
          </Select>
          <span className="help">Upload certificates on the Certificates tab.</span>
        </div>
      )}

      <div className="flabel mb">
        Path rules <span className="badge">{cards.length}</span>
        <InfoTip title="Path rules">
          <p>The longest matching path wins; card 1 is the default route (<code>/</code>) for everything else.</p>
          <p>Each rule sends traffic to one or more endpoints: a Forge service (its healthy replicas), a node port or a raw address. Several endpoints share the traffic by the load-balancing method.</p>
        </InfoTip>
      </div>
      {cards.map((i, n) => {
        const c = cardOf(f, i);
        const proxy = isProxyKind(c.kind);
        const px = c.proxy ?? defaultProxy();
        return (
          <div key={i < 0 ? "default" : (f.rules[i]?._k ?? i)} className="pathcard card">
            <div className="pc-h">
              <span className="pc-n">{n + 1}</span>
              <label className="pc-path">
                <Link2 className="i" />
                <input
                  className="input mono"
                  value={c.path}
                  aria-label="Path"
                  placeholder="/api"
                  readOnly={i < 0}
                  title={i < 0 ? "The default route answers every path the other rules do not" : undefined}
                  onChange={(e) => set(i, { path: e.target.value })}
                />
              </label>
              <div style={{ width: 130 }}>
                <Select
                  aria-label="Answers with"
                  value={proxy ? "proxy" : c.kind}
                  onChange={(e) => {
                    const k = e.target.value as RuleKind;
                    set(
                      i,
                      k === "redirect"
                        ? { kind: k, redirect: c.redirect ?? { to: "", code: 301, keep_path: true } }
                        : k === "static"
                          ? { kind: k, static_root: c.static_root ?? { root: "", index: "index.html", spa: false } }
                          : { kind: c.balance !== "round_robin" || c.standby ? "balancer" : "proxy", proxy: c.proxy ?? defaultProxy(), targets: c.targets.length ? c.targets : firstTarget() },
                    );
                  }}
                >
                  <option value="proxy">Proxy</option>
                  <option value="redirect">Redirect</option>
                  <option value="static">Static files</option>
                </Select>
              </div>
              {i >= 0 ? (
                <button type="button" className="vbtn del" aria-label="Remove path rule" title="Remove path rule" onClick={() => setF((cur) => ({ ...cur, rules: cur.rules.filter((_, k) => k !== i) }))}>
                  <Trash2 className="i" />
                </button>
              ) : (
                <span className="vbtn" aria-hidden />
              )}
            </div>

            {proxy && (
              <>
                <div className="pc-sec">
                  <div className="pc-l">
                    Endpoints <span className="faint">· traffic is shared by the load-balancing method</span>
                  </div>
                  <div className="uphead" style={{ gridTemplateColumns: "14px minmax(0,1fr) minmax(84px,.7fr) 28px" }}>
                    <span />
                    <span>Target</span>
                    <span>Port / address</span>
                    <span />
                  </div>
                  {c.targets.map((t, k) => (
                    <div key={k} className="uprow" style={{ gridTemplateColumns: "14px minmax(0,1fr) minmax(84px,.7fr) 28px" }}>
                      <ArrowRight className="faint" />
                      {t.kind === "swarm" ? (
                        <span className="badge b-vio trunc" title="Swarm routing-mesh target; change it in the advanced editor">
                          swarm {t.service ?? ""}
                        </span>
                      ) : (
                        <Select aria-label="Target" value={targetValue(t)} onChange={(e) => set(i, { targets: c.targets.map((x, m) => (m === k ? pickTarget(x, e.target.value) : x)) })}>
                          {!apps.some((a) => t.kind === "app" && a.id === t.service_id) && t.kind === "app" && <option value={targetValue(t)}>Unknown service</option>}
                          {[...byEnv.entries()].map(([env, list]) => (
                            <optgroup key={env} label={envName(env) || "Services"}>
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
                        <input className="input mono" aria-label="Address (ip:port)" placeholder="192.0.2.10:8080" value={t.address} onChange={(e) => set(i, { targets: c.targets.map((x, m) => (m === k ? { kind: "external", address: e.target.value.trim() } : x)) })} />
                      ) : (
                        <input
                          className="input mono"
                          type="number"
                          min={1}
                          max={65535}
                          aria-label="Port"
                          value={t.port || ""}
                          onChange={(e) => set(i, { targets: c.targets.map((x, m) => (m === k && x.kind !== "external" ? { ...x, port: Number(e.target.value) } : x)) })}
                        />
                      )}
                      <button
                        type="button"
                        className="vbtn del"
                        aria-label="Remove endpoint"
                        title={c.targets.length < 2 ? "A path rule needs at least one endpoint" : "Remove endpoint"}
                        disabled={c.targets.length < 2}
                        onClick={() => set(i, { targets: c.targets.filter((_, m) => m !== k) })}
                      >
                        <X className="i" />
                      </button>
                    </div>
                  ))}
                  <button type="button" className="pc-add" onClick={() => set(i, { targets: [...c.targets, ...(firstTarget().length ? firstTarget() : [{ kind: "external", address: "" } as Target])] })}>
                    <Plus className="i" />
                    Add endpoint
                  </button>
                  {c.standby > 0 && <div className="xs faint mt">Plus {c.standby} standby target{c.standby === 1 ? "" : "s"} (used when every endpoint is down); edit them in the advanced editor.</div>}
                </div>
                <div className="grid g2 pc-sec">
                  <div className="field">
                    <label>Load balancing</label>
                    <Select value={c.balance} onChange={(e) => set(i, { balance: e.target.value as Balance, kind: e.target.value !== "round_robin" || c.standby ? "balancer" : "proxy" })}>
                      {(Object.keys(BALANCE_LABELS) as Balance[]).map((b) => (
                        <option key={b} value={b}>
                          {BALANCE_LABELS[b]}
                          {b === "round_robin" ? " (default)" : ""}
                        </option>
                      ))}
                    </Select>
                  </div>
                  <div className="field">
                    <label>Upstream read timeout</label>
                    <div className="upw">
                      <input className="input mono" type="number" min={1} aria-label="Read timeout in seconds" value={px.read_timeout_s} onChange={(e) => set(i, { proxy: { ...px, read_timeout_s: Number(e.target.value) || 60 } })} />
                      <span>s</span>
                    </div>
                  </div>
                </div>
                <div className="pc-sec">
                  <div className="pc-l">Options</div>
                  <div className="chips">
                    {(
                      [
                        ["strip prefix", "Remove the matched path before proxying", px.strip_prefix, () => set(i, { proxy: { ...px, strip_prefix: !px.strip_prefix } })],
                        ["websockets", "Allow Upgrade: websocket", c.websockets, () => set(i, { websockets: !c.websockets })],
                        ["keep Host header", "Send the client's Host header upstream", px.preserve_host, () => set(i, { proxy: { ...px, preserve_host: !px.preserve_host } })],
                        ["buffering", "Buffer responses at the edge", px.buffering, () => set(i, { proxy: { ...px, buffering: !px.buffering } })],
                      ] as const
                    ).map(([label, tip, on, toggle]) => (
                      <button key={label} type="button" className={`chip ${on ? "on" : ""}`} aria-pressed={on} title={tip} onClick={toggle}>
                        <Check className="i" />
                        {label}
                      </button>
                    ))}
                  </div>
                </div>
              </>
            )}

            {c.kind === "redirect" && (
              <div className="pc-sec grid g2">
                <div className="field">
                  <label>Redirect to</label>
                  <input className="input mono" placeholder="https://example.com" value={c.redirect?.to ?? ""} onChange={(e) => set(i, { redirect: { code: 301, keep_path: true, ...c.redirect, to: e.target.value } })} />
                </div>
                <div className="field">
                  <label>Status</label>
                  <Select value={String(c.redirect?.code ?? 301)} onChange={(e) => set(i, { redirect: { to: "", keep_path: true, ...c.redirect, code: Number(e.target.value) } })}>
                    <option value="301">301 permanent</option>
                    <option value="302">302 found</option>
                    <option value="307">307 temporary</option>
                    <option value="308">308 permanent (keep method)</option>
                  </Select>
                </div>
                <div className="chips">
                  <button type="button" className={`chip ${c.redirect?.keep_path ? "on" : ""}`} aria-pressed={!!c.redirect?.keep_path} title="Append the request path to the target" onClick={() => set(i, { redirect: { to: "", code: 301, ...c.redirect, keep_path: !c.redirect?.keep_path } })}>
                    <Check className="i" />
                    keep path
                  </button>
                </div>
              </div>
            )}

            {c.kind === "static" && (
              <div className="pc-sec grid g2">
                <div className="field">
                  <label>Directory on the edge</label>
                  <input className="input mono" placeholder="/var/www/site" value={c.static_root?.root ?? ""} onChange={(e) => set(i, { static_root: { index: "index.html", spa: false, ...c.static_root, root: e.target.value } })} />
                </div>
                <div className="field">
                  <label>Index file</label>
                  <input className="input mono" value={c.static_root?.index ?? "index.html"} onChange={(e) => set(i, { static_root: { root: "", spa: false, ...c.static_root, index: e.target.value } })} />
                </div>
                <div className="chips">
                  <button type="button" className={`chip ${c.static_root?.spa ? "on" : ""}`} aria-pressed={!!c.static_root?.spa} title="Serve the index file for unknown paths (single-page apps)" onClick={() => set(i, { static_root: { root: "", index: "index.html", ...c.static_root, spa: !c.static_root?.spa } })}>
                    <Check className="i" />
                    single-page app
                  </button>
                </div>
              </div>
            )}
          </div>
        );
      })}
      <button type="button" className="vadd" onClick={() => setF((cur) => ({ ...cur, rules: [...cur.rules, newRule(firstTarget())] }))}>
        <Plus className="i" />
        Add path rule
      </button>

      <div className="flabel mb mt">Site options</div>
      <div className="chips mb">
        <button type="button" className={`chip ${f.spec.gzip ? "on" : ""}`} aria-pressed={!!f.spec.gzip} title="gzip responses" onClick={() => setF((c) => ({ ...c, spec: { ...c.spec, gzip: c.spec.gzip ? undefined : { level: 5, types: [] } } }))}>
          <Check className="i" />
          compress
        </button>
        <button
          type="button"
          className={`chip ${hsts.on ? "on" : ""}`}
          aria-pressed={hsts.on}
          disabled={hsts.disabled}
          title={hsts.hint ?? "Tell browsers to use HTTPS only (Strict-Transport-Security)"}
          onClick={() => setF((c) => ({ ...c, spec: { ...c.spec, hsts: c.spec.hsts === false } }))}
        >
          <Check className="i" />
          HSTS
        </button>
        {hsts.hint && <span className="xs faint" style={{ alignSelf: "center" }}>{hsts.hint}</span>}
      </div>
      <div className="grid g2">
        <div className="field">
          <label>Max request body</label>
          <div className="upw">
            <input className="input mono" type="number" min={0} aria-label="Max request body in MB" value={f.spec.max_body_mb} onChange={(e) => setF((c) => ({ ...c, spec: { ...c.spec, max_body_mb: Number(e.target.value) || 0 } }))} />
            <span>MB</span>
          </div>
        </div>
        <div className="field">
          <label>Rate limit per client IP</label>
          <div className="upw">
            <input className="input mono" type="number" min={0} aria-label="Rate limit in requests per second; 0 is off" value={f.spec.rate_limit} onChange={(e) => setF((c) => ({ ...c, spec: { ...c.spec, rate_limit: Number(e.target.value) || 0 } }))} />
            <span>req/s</span>
          </div>
          <span className="help">0 turns it off.</span>
        </div>
      </div>
      {!site && <p className="xs faint">Access rules, cache, redirects, custom Nginx config and DNS publishing are in the advanced editor after the first save.</p>}
      {tried && problems.length > 0 && (
        <Hint tone="bad">
          <ul style={{ margin: 0, paddingLeft: 16 }}>
            {problems.map((p) => (
              <li key={p}>{p}</li>
            ))}
          </ul>
        </Hint>
      )}
      {site && (
        <p className="xs faint mt">
          Need to stop serving it? Use <b>Remove from edges</b> in the route's menu, or open the <Link to="/ingress/endpoints/$siteId" params={{ siteId: site.id }}>advanced editor</Link>.
        </p>
      )}
    </Drawer>
  );
}
