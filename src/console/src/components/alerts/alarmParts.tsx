// What the alarm list and an open alarm share: colours, the value and names.
import { type Alarm, type AlarmState, type Severity, isTerminalSubject, subjectName } from "../../api/alerts";
import { type FTone, StatusBadge } from "../ui/forge";

export const SEV_FTONE: Record<Severity, FTone> = { critical: "bad", major: "or", warning: "warn", info: "acc" };
export const STATE_FTONE: Record<AlarmState, FTone> = { firing: "bad", resolved: "ok", ended: "" };
export const value = (a: Alarm) => (a.fired_value ? String(a.fired_value.value) : "—");
/** Terminal subjects (D-325) by name, measured ones by id. */
export const subjectLabel = (subject: string) => (isTerminalSubject(subject) ? subjectName(subject) : subject);

export const SevBadge = ({ s }: { s: Severity }) => <StatusBadge status={s} tone={SEV_FTONE[s]} />;
