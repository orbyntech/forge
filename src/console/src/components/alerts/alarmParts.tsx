// What the alarm list and an open alarm share: colours, the value and names.
import { type Alarm, type AlarmState, type Severity, isTerminalSubject, subjectName } from "../../api/alerts";
import { time } from "../ui";
import { type FTone, StatusBadge } from "../ui/forge";

export const SEV_FTONE: Record<Severity, FTone> = { critical: "bad", major: "or", warning: "warn", info: "acc" };
export const STATE_FTONE: Record<AlarmState, FTone> = { firing: "bad", resolved: "ok", ended: "" };
export const value = (a: Alarm) => (a.fired_value ? String(a.fired_value.value) : "—");
/** Terminal subjects (D-325) by name, measured ones by id. */
export const subjectLabel = (subject: string) => (isTerminalSubject(subject) ? subjectName(subject) : subject);

/** How long until a moment, at least a minute: `4 min`. */
export const minutesUntil = (at: number, now = Date.now()) => `${Math.max(1, Math.ceil((at - now) / 60_000))} min`;

/** Firing, resolved or ended; one whose problem is over says when it ends. */
export function AlarmStateBadge({ a }: { a: Pick<Alarm, "state" | "recovering"> }) {
  const r = a.state === "firing" ? a.recovering : undefined;
  if (!r) return <StatusBadge status={a.state} tone={STATE_FTONE[a.state]} />;
  return (
    <span title={`Over since ${time(r.since)}. The alarm ends at ${time(r.until)} if the problem does not come back.`}>
      <StatusBadge status="recovering" tone="warn" label={`recovering, ends in ${minutesUntil(r.until)}`} />
    </span>
  );
}

export const SevBadge = ({ s }: { s: Severity }) => <StatusBadge status={s} tone={SEV_FTONE[s]} />;
