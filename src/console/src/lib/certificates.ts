// What a certificate's record means for people: its state on one edge, the
// Let's Encrypt certificates of every endpoint, and names for their ids.
// No React, no I/O.
import type { Certificate, EdgeCert, Site } from "../api/ingress";
import { shortId } from "./shortId";

/** A certificate with this many days left or fewer needs someone. */
export const CERT_SOON_DAYS = 14;
const DAY = 86_400_000;
/** Forge reads each certificate every six hours. One nobody read for this long is on an edge the endpoint left. */
const FORGOTTEN = 2 * DAY;

export type CertTone = "ok" | "warn" | "bad" | "idle";
export const daysTone = (d?: number): CertTone => (d === undefined ? "idle" : d < 0 ? "bad" : d <= CERT_SOON_DAYS ? "warn" : "ok");
export const daysText = (d?: number) => (d === undefined ? "not checked yet" : d < 0 ? "expired" : `${d} day${d === 1 ? "" : "s"} left`);

/** The state of a Let's Encrypt certificate on one edge, worst first. */
const KINDS = ["expired", "failing", "incomplete", "soon", "unread", "missing", "unchecked", "ok"] as const;

interface CertState {
  kind: (typeof KINDS)[number];
  tone: CertTone;
  label: string;
  /** What is wrong and why, for a tooltip or a line below. */
  why?: string;
  days?: number;
  /** Names of the endpoint without HTTPS. */
  uncovered: string[];
}

const daysLeft = (c: EdgeCert, now: number) => (typeof c.not_after === "number" ? Math.floor((c.not_after - now) / DAY) : c.days_left);

/** What `cert` means for an endpoint that answers `domains`. */
export function certState(cert: EdgeCert | undefined, domains: readonly string[], now = Date.now()): CertState {
  if (!cert) return { kind: "unchecked", tone: "idle", label: daysText(), uncovered: [] };
  const days = daysLeft(cert, now);
  const uncovered = Array.isArray(cert.uncovered) ? cert.uncovered : [];
  const failed = cert.renew_error || undefined;
  const base = { days, uncovered };

  const names = uncovered.length ? `HTTPS fails for ${uncovered.join(", ")}: the certificate does not cover ${uncovered.length === 1 ? "it" : "them"}.` : undefined;
  const why = [names, failed && `The last renewal failed: ${failed}`].filter(Boolean).join(" ") || undefined;

  if (days !== undefined && days < 0) return { ...base, kind: "expired", tone: "bad", label: "expired", why: why ?? "HTTPS fails for every domain." };
  if (uncovered.length) {
    // A domain taken off the endpoint can still be on the edge until the next apply.
    const all = new Set([...domains, ...uncovered]).size;
    return { ...base, kind: "incomplete", tone: "warn", label: `${all - uncovered.length} of ${all} domains`, why };
  }
  if (failed) return { ...base, kind: "failing", tone: "bad", label: "renewal failing", why };
  if (cert.missing) return { ...base, kind: "missing", tone: "idle", label: "not issued" };
  if (days === undefined) return cert.error ? { ...base, kind: "unread", tone: "warn", label: "could not be read", why: cert.error } : { ...base, kind: "unchecked", tone: "idle", label: daysText() };

  return { ...base, kind: days <= CERT_SOON_DAYS ? "soon" : "ok", tone: daysTone(days), label: daysText(days), why: cert.error ? `Could not be read at the last check: ${cert.error}` : undefined };
}

/** Whether somebody has to look at it: it ended, ends soon, does not renew or leaves names out. */
export const needsSomeone = (s: CertState) => s.kind === "expired" || s.kind === "failing" || s.kind === "incomplete" || s.kind === "soon";

/** A Let's Encrypt endpoint over its edges: the worst state and the fewest days left. */
export function endpointCertificate(site: Site): { worst?: CertState; days?: number } {
  const states = site.config.edges.map((e) => certState(site.edge_status[e]?.cert, site.config.spec.domains));
  const days = states.flatMap((s) => (s.days === undefined ? [] : [s.days]));

  return {
    worst: states.sort((a, b) => KINDS.indexOf(a.kind) - KINDS.indexOf(b.kind))[0],
    days: days.length ? Math.min(...days) : undefined,
  };
}

/** A Let's Encrypt certificate: one for each endpoint and edge. */
export interface SiteCertificate {
  /** `<site id>@<server id>`, as alert rules and alarms name it. */
  id: string;
  siteId: string;
  /** "shop on lab-a". */
  name: string;
  state: CertState;
}

/** Every Let's Encrypt certificate alert rules can watch: on an edge the endpoint is applied to, and read lately. */
export function siteCertificates(sites: readonly Site[], nodeName: (id: string) => string, now = Date.now()): SiteCertificate[] {
  return sites
    .filter((s) => s.config.spec.tls === "acme")
    .flatMap((s) =>
      Object.entries(s.edge_status).flatMap(([edge, st]) => {
        const read = st.cert?.checked_at;
        if (!st.cert || st.status === "removed" || read === undefined || now - read >= FORGOTTEN) return [];

        return [{ id: `${s.id}@${edge}`, siteId: s.id, name: `${s.name} on ${nodeName(edge)}`, state: certState(st.cert, s.config.spec.domains, now) }];
      }),
    );
}

/** The endpoint of a Let's Encrypt certificate's id; `undefined` for an uploaded one. */
export function siteOfCertificate(id: string): string | undefined {
  const at = id.indexOf("@");
  return at > 0 ? id.slice(0, at) : undefined;
}

/** A name for a certificate id, whether or not it still exists. */
export function certificateName(id: string, known: { sites: readonly Site[]; uploaded: readonly Pick<Certificate, "id" | "name">[]; nodeName: (id: string) => string }): string {
  const siteId = siteOfCertificate(id);
  if (siteId === undefined) return known.uploaded.find((c) => c.id === id)?.name ?? `certificate ${shortId(id)}`;
  const site = known.sites.find((s) => s.id === siteId)?.name ?? `endpoint ${shortId(siteId)}`;

  return `${site} on ${known.nodeName(id.slice(siteId.length + 1))}`;
}
