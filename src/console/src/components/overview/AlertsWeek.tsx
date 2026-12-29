// The week's alarms: how many, how fast they were over, and the loudest rules.
import { Link } from "@tanstack/react-router";
import { BellRing } from "lucide-react";

import { useAlarmStats } from "../../api/alerts";
import { MiniBars, dayLabel } from "../charts/Mini";
import { duration } from "../ui";
import { Card } from "../ui/forge";

export function AlertsWeek() {
  const s = useAlarmStats(7 * 86_400_000).data;
  const fired = s?.per_day.reduce((n, d) => n + d.fired, 0) ?? 0;
  if (!s?.available || !fired) return null;
  const rules = s.per_rule.slice(0, 4);
  const top = Math.max(...rules.map((r) => r.fired), 1);
  return (
    <Card title="Alerts this week" icon={<BellRing className="i" />} aside={<Link className="btn sm" to="/alerts" search={{ tab: "rules" }}>Rules</Link>}>
      <div className="mb-3 flex items-end gap-4">
        <div>
          <div className="text-lg font-semibold tabular-nums">{fired}</div>
          <div className="text-2xs text-muted">Fired</div>
        </div>
        <div>
          <div className="text-lg font-semibold whitespace-nowrap tabular-nums">{s.mttr_ms === null ? "—" : duration(s.mttr_ms)}</div>
          <div className="text-2xs whitespace-nowrap text-muted">Mean time to resolve</div>
        </div>
        <div className="ml-auto w-28">
          <MiniBars points={s.per_day.slice(-7).map((d) => ({ v: d.fired, label: dayLabel(d.t), color: d.fired ? "warn" : "mute" }))} unit=" fired" caption="Last 7 days" />
        </div>
      </div>
      <ul className="ov-rules">
        {rules.map((r) => (
          <li key={r.rule_id || r.rule_name}>
            <span className="trunc" title={r.rule_name}>{r.rule_name}</span>
            <span className="bar w"><i style={{ width: `${(r.fired / top) * 100}%` }} /></span>
            <b className="mono sm">{r.fired}</b>
          </li>
        ))}
      </ul>
    </Card>
  );
}
