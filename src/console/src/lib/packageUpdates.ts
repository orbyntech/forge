// What the console makes of the package-update rows: how large and how
// urgent an update is, which ones are new to this browser, and what one
// disturbs on its node.
import type { CatalogPackage, Service, UpdateKind, UpdateRow } from "../api/types";
import { upstream } from "./packageVersion";

type Tone = "ok" | "accent" | "warn" | "bad";

/** Name, colour and meaning of an update's size, most important first. */
export const UPDATE_KIND: Record<UpdateKind, { label: string; tone: Tone; hint: string }> = {
  major: { label: "Major", tone: "bad", hint: "Breaking changes are likely; plan the upgrade." },
  minor: { label: "Minor", tone: "accent", hint: "New features; read the release notes first." },
  patch: { label: "Patch", tone: "ok", hint: "Bug and security fixes; no behaviour changes expected." },
  revision: { label: "Security or packaging", tone: "ok", hint: "Same version in a new package build, often a security fix." },
};
export const UPDATE_KINDS = Object.keys(UPDATE_KIND) as UpdateKind[];

const rank = (r: UpdateRow) => (r.kind ? UPDATE_KINDS.indexOf(r.kind) : UPDATE_KINDS.length);

/** The updates to tell people about, major ones first; skipped and postponed ones are left out. */
export const pendingUpdates = (rows: readonly UpdateRow[]): UpdateRow[] =>
  rows.filter((r) => r.kind && !r.quiet).sort((a, b) => rank(a) - rank(b) || a.name.localeCompare(b.name));

/** The two versions of an update, short where that still tells them apart. */
export function updateVersions(r: Pick<UpdateRow, "installed" | "candidate" | "kind">): { from: string; to: string } {
  const from = upstream(r.installed);
  const to = upstream(r.candidate);
  return from === to && r.kind !== "revision" ? { from: r.installed, to: r.candidate } : { from, to };
}

/** `29.10.2 → 29.11.0`; a new package build of the same version is that version alone. */
export function updateText(r: Pick<UpdateRow, "installed" | "candidate" | "kind">): string {
  const { from, to } = updateVersions(r);
  return from === to ? to : `${from} → ${to}`;
}

/** The versions already shown, per installation. */
type SeenUpdates = Record<string, string[]>;
/** Versions remembered per installation: enough for any that could be offered again. */
const KEEP = 20;

/** Reads what {@link markSeen} stored; anything else counts as nothing seen. */
export function toSeen(v: unknown): SeenUpdates {
  if (!v || typeof v !== "object" || Array.isArray(v)) return {};
  return Object.fromEntries(Object.entries(v).flatMap(([id, l]) => (Array.isArray(l) ? [[id, l.filter((x): x is string => typeof x === "string")]] : [])));
}

/** The updates nobody opened the bell for yet: each installation and offered version counts once. */
export const newUpdates = (rows: readonly UpdateRow[], seen: SeenUpdates): UpdateRow[] =>
  pendingUpdates(rows).filter((r) => !seen[r.installation_id]?.includes(r.candidate));

/** `seen` with the updates of `rows` added; installations that are gone are dropped. */
export function markSeen(rows: readonly UpdateRow[], seen: SeenUpdates): SeenUpdates {
  const added = new Map(newUpdates(rows, seen).map((r) => [r.installation_id, r.candidate]));
  return Object.fromEntries(
    rows.flatMap(({ installation_id: id }): [string, string[]][] => {
      const now = added.get(id);
      const all = [...(seen[id] ?? []), ...(now === undefined ? [] : [now])];
      return all.length ? [[id, all.slice(-KEEP)]] : [];
    }),
  );
}

/** Whether a package keeps data of its own, so that a backup belongs before an update. */
export const keepsData = (p: Pick<CatalogPackage, "category"> | undefined) => !!p && !["runtimes", "web", "tools"].includes(p.category);

/** The services on the update's node that it interrupts: with Docker every container, else those that use the package. */
export const servicesAffected = (services: readonly Service[], r: Pick<UpdateRow, "server_id" | "package">): Service[] =>
  services.filter(
    (s) =>
      (s.instances ?? []).some((i) => i.server_id === r.server_id) &&
      (r.package === "docker"
        ? s.runtime !== "systemd"
        : (s.spec?.dependencies ?? []).some((d) => d.package === r.package) || (s.spec?.env_files ?? []).some((f) => f.includes(`/pkgs/${r.package}.env`))),
  );
