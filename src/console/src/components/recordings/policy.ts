// The setting for recordings in words, and its form (D-337).
import type { RecordWhere, RecordingPolicy, RecordingSettings } from "../../api/recordings";
import { bytes } from "../../lib/format";

export const WHERE: Record<RecordWhere, { label: string; help: string }> = {
  protected: { label: "On nodes of protected environments", help: "Shells on nodes where something of a protected environment runs, and in containers there." },
  everywhere: { label: "On every node", help: "Every shell on a node or in a container." },
  nowhere: { label: "Nowhere", help: "No shell is recorded. The output a command rule keeps is still kept." },
};

const LONGEST_DAYS = 365;
const LARGEST_GB = 10_000;
const GIB = 1024 ** 3;

const days = (n: number) => `${n} ${n === 1 ? "day" : "days"}`;

/** What is recorded, and what happens when that fails. */
export function policyText(p: RecordingPolicy): string {
  if (p.record === "nowhere") return `Shells are not recorded. Output that a command rule keeps is deleted after ${days(p.keep_days)}.`;
  const where = p.record === "everywhere" ? "Every shell is recorded" : "Shells are recorded on nodes of protected environments";
  return `${where} and kept for ${days(p.keep_days)}. A shell that cannot be recorded ${p.required ? "is refused, or ended" : "goes on, and an alarm says so"}.`;
}

/** The space recordings take and may take; empty on a server that says neither. */
export function spaceText(p: RecordingSettings): string {
  const used = p.used_bytes === null ? "" : bytes(p.used_bytes);
  if (p.max_gb === null) return used && `Recordings take ${used}.`;
  const most = bytes(p.max_gb * GIB);
  return used ? `Recordings take ${used} of ${most}.` : `Recordings may take ${most}.`;
}

export interface PolicyForm {
  record: RecordWhere;
  /** As typed. */
  keep: string;
  /** GiB, as typed; `null` on a server without the limit. */
  max: string | null;
  required: boolean;
}

/** A whole number from 1 to `most`, or `null`. */
function whole(typed: string, most: number): number | null {
  const t = typed.trim();
  return /^\d+$/.test(t) && Number(t) >= 1 && Number(t) <= most ? Number(t) : null;
}

/** The setting of a form, or what is wrong with it. */
export function policyOf(f: PolicyForm): RecordingPolicy | string {
  const keep = whole(f.keep, LONGEST_DAYS);
  if (keep === null) return `Days to keep: 1 to ${LONGEST_DAYS}`;
  const max = f.max === null ? null : whole(f.max, LARGEST_GB);
  if (f.max !== null && max === null) return `Space: 1 to ${LARGEST_GB} GiB`;
  return { record: f.record, keep_days: keep, required: f.required, max_gb: max };
}
