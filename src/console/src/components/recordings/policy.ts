// The setting for recordings in words, and its form (D-337).
import type { RecordWhere, RecordingPolicy } from "../../api/recordings";

export const WHERE: Record<RecordWhere, { label: string; help: string }> = {
  protected: { label: "On nodes of protected environments", help: "Shells on nodes where something of a protected environment runs, and in containers there." },
  everywhere: { label: "On every node", help: "Every shell on a node or in a container." },
  nowhere: { label: "Nowhere", help: "No shell is recorded. The output a command rule keeps is still kept." },
};

const LONGEST_DAYS = 365;

const days = (n: number) => `${n} ${n === 1 ? "day" : "days"}`;

/** What is recorded, and what happens when that fails. */
export function policyText(p: RecordingPolicy): string {
  if (p.record === "nowhere") return `Shells are not recorded. Output that a command rule keeps is deleted after ${days(p.keep_days)}.`;
  const where = p.record === "everywhere" ? "Every shell is recorded" : "Shells are recorded on nodes of protected environments";
  return `${where} and kept for ${days(p.keep_days)}. A shell that cannot be recorded ${p.required ? "is refused, or ended" : "goes on, and an alarm says so"}.`;
}

export interface PolicyForm {
  record: RecordWhere;
  /** As typed. */
  keep: string;
  required: boolean;
}

/** The setting of a form, or what is wrong with it. */
export function policyOf(f: PolicyForm): RecordingPolicy | string {
  const keep = f.keep.trim();
  if (!/^\d+$/.test(keep) || Number(keep) < 1 || Number(keep) > LONGEST_DAYS) return `Days to keep: 1 to ${LONGEST_DAYS}`;
  return { record: f.record, keep_days: Number(keep), required: f.required };
}
