// The endpoint options that agents before 0.1.13 refuse. The server does not
// apply an endpoint that has one to such an agent, so an option at its
// default is left out of the body, never sent. Pure.
import type { ProxyOptions, RouteRule, SecurityHeaders, SiteSpec, UnavailablePage } from "../../api/ingress";

/** The server's limits: characters, for `html` and `csp` bytes. */
export const PAGE_LIMITS = { title: 120, message: 1000, html: 64 * 1024, csp: 4096 } as const;
const SEND_TIMEOUT_S = 60;
const MAX_TIMEOUT_S = 3600;

const bytesOf = (s: string) => new TextEncoder().encode(s).length;

function headersBody(h: SecurityHeaders | undefined): SecurityHeaders | undefined {
  const csp = h?.csp?.trim();
  const out: SecurityHeaders = {
    ...(h?.nosniff ? { nosniff: true } : {}),
    ...(h?.frame ? { frame: h.frame } : {}),
    ...(h?.referrer ? { referrer: h.referrer } : {}),
    ...(csp ? { csp } : {}),
  };

  return Object.keys(out).length ? out : undefined;
}

/** `{}` asks for the default page, so an empty one is kept. */
function pageBody(p: UnavailablePage | undefined): UnavailablePage | undefined {
  if (!p) return undefined;
  const title = p.title?.trim();
  const message = p.message?.trim();

  return { ...(title ? { title } : {}), ...(message ? { message } : {}), ...(p.html?.trim() ? { html: p.html } : {}) };
}

/** The options of `s` that differ from their default; the others are `undefined`. */
export const optionsBody = (s: SiteSpec): Pick<SiteSpec, "default_site" | "ignore_invalid_headers" | "headers" | "maintenance" | "unavailable"> => ({
  default_site: s.default_site || undefined,
  ignore_invalid_headers: s.ignore_invalid_headers === false ? false : undefined,
  headers: headersBody(s.headers),
  maintenance: s.maintenance || undefined,
  unavailable: pageBody(s.unavailable),
});

/** Proxy options with the new ones only where they differ from their default. */
export function proxyBody({ request_buffering, send_timeout_s, ...rest }: ProxyOptions): ProxyOptions {
  return {
    ...rest,
    ...(request_buffering === false ? { request_buffering } : {}),
    ...(send_timeout_s !== undefined && send_timeout_s !== SEND_TIMEOUT_S ? { send_timeout_s } : {}),
  };
}

/** A path rule's own addresses and rate; none on a redirect, which Nginx answers first. */
export function ruleLimits(r: RouteRule): Pick<RouteRule, "access" | "rate_limit" | "rate_burst"> {
  if (r.kind === "redirect") return {};

  return {
    ...(r.access ? { access: { deny: r.access.deny ?? [], allow: r.access.allow ?? [] } } : {}),
    ...(r.rate_limit !== undefined ? { rate_limit: r.rate_limit } : {}),
    ...(r.rate_limit && r.rate_burst ? { rate_burst: r.rate_burst } : {}),
  };
}

/** Whether the path's own addresses would let in who the endpoint keeps out. */
const opensPath = (spec: SiteSpec, r: RouteRule): boolean =>
  r.kind !== "redirect" && !!spec.access?.allow?.length && !!r.access?.deny?.length && !r.access.allow?.length;

/** What the server would refuse in these options, in plain words. */
export function optionProblems(spec: SiteSpec, rules: RouteRule[]): string[] {
  const out: string[] = [];
  const csp = spec.headers?.csp?.trim() ?? "";
  const page = spec.unavailable;
  const badTimeout = (p: ProxyOptions | undefined) => p?.send_timeout_s !== undefined && !(p.send_timeout_s >= 1 && p.send_timeout_s <= MAX_TIMEOUT_S);
  const proxies = (kind: SiteSpec["kind"]) => kind !== "redirect" && kind !== "static";

  // eslint-disable-next-line no-control-regex -- the server refuses control characters
  if (/["\\$\u0000-\u001f\u007f]/.test(csp)) out.push('The content security policy cannot contain ", \\ or $.');
  if (bytesOf(csp) > PAGE_LIMITS.csp) out.push(`The content security policy is longer than ${PAGE_LIMITS.csp} characters.`);
  if ([...(page?.title ?? "")].length > PAGE_LIMITS.title) out.push(`The title of the page for visitors is longer than ${PAGE_LIMITS.title} characters.`);
  if ([...(page?.message ?? "")].length > PAGE_LIMITS.message) out.push(`The message of the page for visitors is longer than ${PAGE_LIMITS.message} characters.`);
  if (bytesOf(page?.html ?? "") > PAGE_LIMITS.html) out.push("The HTML of the page for visitors is larger than 64 KiB.");
  if ((proxies(spec.kind) && badTimeout(spec.proxy)) || rules.some((r) => proxies(r.kind) && badTimeout(r.proxy))) out.push(`A send timeout is 1 to ${MAX_TIMEOUT_S} seconds.`);
  for (const r of rules) if (opensPath(spec, r)) out.push(`${r.path}: refusing addresses there lets everybody else in. Fill in "Allow only" for this path too.`);

  return out;
}

const S3 = { timeout_s: 600, max_body_mb: 10_240 } as const;

/** `spec` set up for an object storage (S3) behind its default route, and what that changed. */
export function objectStorage(spec: SiteSpec, proxy: ProxyOptions): { spec: SiteSpec; changes: string[] } {
  const send = proxy.send_timeout_s ?? SEND_TIMEOUT_S;
  const changes = [
    proxy.request_buffering !== false && "requests go to the app as they arrive",
    proxy.buffering && "response buffering off",
    spec.ignore_invalid_headers !== false && "unusual request headers reach the app",
    proxy.read_timeout_s !== S3.timeout_s && `read timeout ${proxy.read_timeout_s} → ${S3.timeout_s} s`,
    send !== S3.timeout_s && `send timeout ${send} → ${S3.timeout_s} s`,
    spec.max_body_mb !== S3.max_body_mb && `max request body ${spec.max_body_mb} → ${S3.max_body_mb} MB`,
  ].filter((c) => typeof c === "string");

  return {
    spec: {
      ...spec,
      ignore_invalid_headers: false,
      max_body_mb: S3.max_body_mb,
      proxy: { ...proxy, request_buffering: false, buffering: false, read_timeout_s: S3.timeout_s, send_timeout_s: S3.timeout_s },
    },
    changes,
  };
}
