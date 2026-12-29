// Alerts (design/plans/mockups/alerts.html): rules raise alarms; policies
// route alarms to channels; silences mute; delivery history shows every
// message. KPIs come from `GET /alarms/stats`. The tab and the open alarm live
// in the URL: `?alarm=<id>` is the link in notification messages.
import { Link, useNavigate, useSearch } from "@tanstack/react-router";
import { Activity, Bell, BellOff, Check, Clock, Link2, Pencil, Plus, Send, Siren, SlidersHorizontal, Trash2, Users } from "lucide-react";
import { useState } from "react";

import {
  type Alarm,
  type AlarmEvent,
  type AlarmState,
  type AlertRule,
  type Severity,
  APPROVAL_NEEDED,
  SESSION_UNRECORDED,
  isAskedSubject,
  isTerminalSubject,
  subjectName,
  useAcknowledge,
  useAddNote,
  useAlarm,
  useAlarmStats,
  useAlarms,
  useAlertRules,
  useDeleteRule,
  useSaveRule,
} from "../api/alerts";
import { useMyCapabilities } from "../api/access";
import { useServers } from "../api/hooks";
import { useChannels, useDeliveries, usePolicies } from "../api/notifications";
import { nodeName } from "../api/types";
import { useCrumbs } from "../app/crumbs";
import type { AlertTab } from "../app/router";
import { errorText, useToast } from "../app/toast";
import { ChannelsTab } from "../components/alerts/ChannelsTab";
import { DeliveriesTab } from "../components/alerts/DeliveriesTab";
import { PoliciesTab } from "../components/alerts/PoliciesTab";
import { RuleDialog } from "../components/alerts/RuleDialog";
import { SilenceDialog, type SilencePrefill, SilencedMarker, SilencesTab, prefillFromAlarm } from "../components/alerts/SilencesTab";
import { DeliveryBadge, POLICY_ROLE_HINT, eventLabel, lastResult, useNotificationRights } from "../components/alerts/parts";
import { terminalRuleText, valueText } from "../components/alerts/terminalRule";
import { MiniArea, MiniBars, type MiniPoint, SegBar, dayLabel } from "../components/charts/Mini";
import { Confirm, Drawer, ErrorNote, Field, Mono, Skeleton, Switch, TextArea, ago, duration, short, time } from "../components/ui";
import { type Column, DataTable } from "../components/ui/datatable";
import { FEmpty, type FTone, Kpi, PageHead, StatusBadge, TabBar } from "../components/ui/forge";
import { PrincipalName } from "../components/PrincipalName";
import { shortId } from "../lib/shortId";

const DAY = 86_400_000;
const SEV_RANK: Record<Severity, number> = { critical: 0, major: 1, warning: 2, info: 3 };
const SEV_FTONE: Record<Severity, FTone> = { critical: "bad", major: "or", warning: "warn", info: "acc" };
const STATE_FTONE: Record<AlarmState, FTone> = { firing: "bad", resolved: "ok", ended: "" };
const value = (a: Alarm) => (a.fired_value ? String(a.fired_value.value) : "—");
/** Terminal subjects (D-325) by name, measured ones by id. */
const subjectLabel = (subject: string) => (isTerminalSubject(subject) ? subjectName(subject) : subject);

const SevBadge = ({ s }: { s: Severity }) => <StatusBadge status={s} tone={SEV_FTONE[s]} />;


export function Alerts() {
  useCrumbs([{ label: "Alerts" }]);
  const { tab: tabParam, alarm, silence } = useSearch({ from: "/alerts" });
  const navigate = useNavigate();
  const tab = tabParam ?? "alarms";
  const go = (next: { tab: AlertTab; alarm?: string; silence?: string }) =>
    void navigate({ to: "/alerts", search: { tab: next.tab === "alarms" ? undefined : next.tab, alarm: next.alarm, silence: next.silence }, replace: true });
  const openAlarm = (id: string) => go({ tab, alarm: id });
  const openSilence = (id: string) => go({ tab: "silences", silence: id });
  // Mounted only while open, so its form starts from the prefill each time.
  const [silencing, setSilencing] = useState<SilencePrefill | "blank" | null>(null);
  const [newRule, setNewRule] = useState(false);
  const silenceAlarm = (a: Alarm) => setSilencing(prefillFromAlarm(a));
  const can = useNotificationRights().policies;

  const firing = useAlarms(true);
  const rules = useAlertRules();
  const policies = usePolicies();
  const channels = useChannels();
  const stats = useAlarmStats(7 * DAY);
  const st = stats.data;
  const firingList = Array.isArray(firing.data) ? firing.data : [];
  const ruleList = Array.isArray(rules.data) ? rules.data : [];
  const critical = firingList.filter((a) => a.severity === "critical").length;
  const perDay: MiniPoint[] = (st?.per_day ?? []).map((d) => ({ v: d.fired, label: dayLabel(d.t), color: d.fired ? "bad" : "mute", note: d.resolved ? `${d.resolved} resolved` : undefined }));
  const perRule: MiniPoint[] = [...(st?.per_rule ?? [])].sort((a, b) => b.fired - a.fired).slice(0, 12).map((r) => ({ v: r.fired, label: r.rule_name, color: "warn" }));
  const del = st?.deliveries ?? { sent: 0, failed: 0, pending: 0 };
  const statsNote = stats.isError ? "Stats unavailable" : st && !st.available ? "Stats need a newer server" : undefined;

  return (
    <>
      <PageHead
        title="Alerts"
        sub="Rules raise alarms; policies decide who hears about them and through which channel."
        info={
          <ol>
            <li>A <b>rule</b> watches a subject and raises an <b>alarm</b> while its condition holds.</li>
            <li>A <b>policy</b> matches alarms by severity and scope and sends them to <b>channels</b>.</li>
            <li>A <b>silence</b> holds notifications back for a while; alarms still show.</li>
            <li><b>Delivery history</b> shows every message, its attempts and errors.</li>
          </ol>
        }
        actions={
          <>
            <button type="button" className="btn" disabled={!can} title={can ? "Hold back notifications for a while" : POLICY_ROLE_HINT} onClick={() => setSilencing("blank")}>
              <Clock className="i" />
              Silence
            </button>
            <button type="button" className="btn pri" onClick={() => setNewRule(true)}>
              <Plus className="i" />
              Rule
            </button>
          </>
        }
      />
      <div className="grid g4 mb">
        <Kpi
          icon={<Bell className="i" />}
          label="Firing"
          value={firing.isError ? "—" : firingList.length}
          sub={firing.isError ? "Alarms unavailable" : critical ? `${critical} critical` : "none critical"}
          tone={critical ? "bad" : firingList.length ? "warn" : undefined}
          art={perDay.length ? <MiniBars points={perDay} unit=" fired" caption="Alarms fired per day · 7d" /> : statsNote && <span className="xs faint">{statsNote}</span>}
        />
        <Kpi
          icon={<SlidersHorizontal className="i" />}
          label="Rules"
          value={rules.isError ? "—" : ruleList.length}
          sub={`${ruleList.filter((r) => r.enabled).length} enabled`}
          art={perRule.length ? <MiniBars points={perRule} unit=" fired" caption="Times fired per rule · 7d" /> : undefined}
        />
        <Kpi
          icon={<Send className="i" />}
          label="Deliveries (7d)"
          value={st?.available ? del.sent + del.failed + del.pending : "—"}
          sub={st?.available ? `${del.failed} failed` : (statsNote ?? " ")}
          tone={del.failed ? "warn" : undefined}
          art={
            st?.available ? (
              <SegBar
                parts={[
                  { v: del.sent, color: "ok", label: "sent" },
                  { v: del.pending, color: "warn", label: "pending" },
                  { v: del.failed, color: "bad", label: "failed" },
                ]}
              />
            ) : undefined
          }
        />
        <Kpi
          icon={<Clock className="i" />}
          label="Time to resolve"
          value={st?.mttr_ms ? duration(st.mttr_ms) : "—"}
          sub={st?.available ? "mean, last 7 days" : (statsNote ?? " ")}
          art={
            perDay.length > 1 ? (
              <MiniArea points={(st?.per_day ?? []).map((d) => ({ v: d.resolved, label: dayLabel(d.t) }))} color="ok" unit=" resolved" caption="Resolved per day · 7d" />
            ) : undefined
          }
        />
      </div>
      <TabBar<AlertTab>
        label="Alerts sections"
        value={tab}
        onChange={(t) => go({ tab: t })}
        tabs={[
          { id: "alarms", label: "Alarms", icon: <Bell className="i" />, count: firingList.length },
          { id: "rules", label: "Rules", icon: <SlidersHorizontal className="i" />, count: ruleList.length },
          { id: "policies", label: "Policies", icon: <Activity className="i" />, count: Array.isArray(policies.data) ? policies.data.length : undefined },
          { id: "channels", label: "Channels", icon: <Link2 className="i" />, count: Array.isArray(channels.data) ? channels.data.length : undefined },
          { id: "deliveries", label: "Delivery history", icon: <Users className="i" /> },
          { id: "silences", label: "Silences", icon: <BellOff className="i" /> },
        ]}
      />
      <div className="mt">
        {tab === "alarms" ? (
          <AlarmsTab onOpen={openAlarm} onSilence={silenceAlarm} onOpenSilence={openSilence} />
        ) : tab === "rules" ? (
          <RulesTab />
        ) : tab === "policies" ? (
          <PoliciesTab onOpenChannels={() => go({ tab: "channels" })} />
        ) : tab === "channels" ? (
          <ChannelsTab />
        ) : tab === "silences" ? (
          <SilencesTab openId={silence} onOpen={(id) => go({ tab: "silences", silence: id })} onOpenAlarms={() => go({ tab: "alarms" })} />
        ) : (
          <DeliveriesTab onOpenAlarm={openAlarm} onOpenSilence={openSilence} />
        )}
      </div>
      {alarm && <AlarmDrawer key={alarm} id={alarm} onClose={() => go({ tab, silence })} onSilence={silenceAlarm} onOpenSilence={openSilence} />}
      {silencing && <SilenceDialog prefill={silencing === "blank" ? undefined : silencing} onClose={() => setSilencing(null)} onCreated={openSilence} />}
      {newRule && <RuleDialog rule={null} onClose={() => setNewRule(false)} />}
    </>
  );
}

function AlarmsTab({ onOpen, onSilence, onOpenSilence }: { onOpen: (id: string) => void; onSilence: (a: Alarm) => void; onOpenSilence: (id: string) => void }) {
  const can = useNotificationRights().policies;
  const ack = useAcknowledge();
  const toast = useToast();
  const q = useAlarms(false);
  const nodes = useServers().data ?? [];
  const name = (a: Alarm) => {
    const id = a.server ?? a.resource?.id ?? "";
    const n = nodes.find((s) => s.id === id);
    const host = n ? nodeName(n) : shortId(id);
    // Installations and certificates (D-118) say what they are; a package is shown by its node.
    if (a.resource?.kind === "installation") return `package on ${host}`;
    if (a.resource?.kind === "certificate") return `certificate ${shortId(a.resource.id ?? "")}`;
    return host || "—";
  };
  const columns: Column<Alarm>[] = [
    { id: "sev", header: "Severity", sort: (a) => SEV_RANK[a.severity] ?? 9, cell: (a) => <SevBadge s={a.severity} /> },
    {
      id: "alarm",
      header: "Alarm",
      sort: (a) => a.title,
      cell: (a) => (
        <span style={{ minWidth: 0, display: "block" }}>
          <b className="trunc" style={{ display: "block", maxWidth: 360 }} title={a.title}>
            {a.title}
          </b>
          <span className={isTerminalSubject(a.subject) ? "xs faint" : "mono xs faint"}>{subjectLabel(a.subject)}</span>
        </span>
      ),
    },
    { id: "target", header: "Target", sort: (a) => name(a), cell: (a) => <span className="sm">{name(a)}</span> },
    {
      id: "value",
      header: "Value",
      cell: (a) => (
        <span className="trunc" style={{ display: "block", maxWidth: 260 }} title={value(a)}>
          <Mono>{value(a)}</Mono>
        </span>
      ),
    },
    {
      id: "state",
      header: "State",
      sort: (a) => a.state,
      cell: (a) => (
        <span className="row wrap" style={{ gap: 4 }}>
          <StatusBadge status={a.state} tone={STATE_FTONE[a.state]} />
          {a.acknowledged_at && a.state === "firing" && <StatusBadge status="acknowledged" />}
          {a.silence && <SilencedMarker until={a.silence.until} reason={a.silence.reason} onOpen={() => onOpenSilence(a.silence?.silence_id ?? "")} />}
        </span>
      ),
    },
    { id: "since", header: "Since", sort: (a) => -a.fired_at, cell: (a) => <span className="sm" title={time(a.fired_at)}>{ago(a.fired_at)}</span> },
    {
      id: "act",
      header: "",
      label: "Actions",
      right: true,
      cell: (a) =>
        a.state === "firing" ? (
          <span className="row" style={{ gap: 4, justifyContent: "flex-end" }} onClick={(e) => e.stopPropagation()}>
            {!a.acknowledged_at && (
              <button type="button" className="btn sm" disabled={ack.isPending} onClick={() => ack.mutate({ id: a.id, note: "" }, { onSuccess: () => toast("Acknowledged"), onError: (e) => toast(errorText(e), "error") })}>
                Ack
              </button>
            )}
            {!a.silence && (
              <button type="button" className="vbtn" aria-label={`Silence ${a.title}`} title={can ? "Silence: hold back its notifications" : POLICY_ROLE_HINT} disabled={!can} onClick={() => onSilence(a)}>
                <BellOff className="i" />
              </button>
            )}
          </span>
        ) : null,
    },
  ];
  return (
    <DataTable
      rows={q.data}
      rowKey={(a) => a.id}
      columns={columns}
      noun="alarms"
      storageKey="alarms"
      sort="sev"
      loading={q.isLoading}
      error={q.error}
      text={(a) => `${a.title} ${a.subject} ${subjectLabel(a.subject)} ${name(a)} ${isTerminalSubject(a.subject) ? value(a) : ""}`}
      placeholder="Search alarms, subjects, targets…"
      quick={{ get: (a) => a.state, tone: (s) => STATE_FTONE[s as AlarmState] ?? "" }}
      facets={[
        { label: "Severity", get: (a) => a.severity },
        { label: "Target", get: (a) => name(a) },
      ]}
      onRow={(a) => onOpen(a.id)}
      empty={
        <FEmpty icon={<Siren className="i" />} title="No alarms yet">
          Alarms appear here when a rule's condition holds.
        </FEmpty>
      }
    />
  );
}

/** Messages sent for one alarm: event, channel and outcome, newest first. */
function AlarmNotifications({ alarmId }: { alarmId: string }) {
  const q = useDeliveries({ alarm: alarmId });
  const list = q.data ?? [];
  return (
    <div>
      <h3 className="mb mt">Notifications</h3>
      {q.isLoading ? (
        <Skeleton rows={2} />
      ) : q.isError ? (
        <ErrorNote error={q.error} />
      ) : list.length === 0 ? (
        <p className="sm muted">No message was sent for this alarm. A policy that matches an alarm sends one to its channels.</p>
      ) : (
        <div className="col" style={{ gap: 0 }}>
          {list.map((d) => (
            <div key={d.id} className="row" style={{ padding: "5px 0", gap: 8, minWidth: 0 }}>
              <DeliveryBadge status={d.status} />
              <span className="sm">{eventLabel(d)}</span>
              <span className="grow trunc sm muted" title={`${d.channel_name ?? d.channel_id}${d.policy_name ? ` · ${d.policy_name}` : ""}`}>
                → {d.channel_name ?? short(d.channel_id)}
                {d.status === "cancelled" && d.detail ? ` · ${d.detail}` : d.status === "failed" ? ` · ${lastResult(d)}` : ""}
              </span>
              <span className="xs faint" title={time(d.created_at)}>
                {ago(d.created_at)}
              </span>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

const EVENT_TONE: Record<string, string> = { fired: "bad", matched: "warn", acknowledged: "warn", unacknowledged: "", resolved: "ok", ended: "", note: "" };

/** An event's name; `matched` is another match of a terminal rule while its alarm fires. */
const eventName = (kind: string) => (kind === "matched" ? "matched again" : kind);

/** Where to look next: the commands of the terminal, or the requests to decide. */
function TerminalLink({ alarm }: { alarm: { subject: string; events: AlarmEvent[] } }) {
  const allowed = useMyCapabilities().data?.history_view;
  const session = (Array.isArray(alarm.events) ? alarm.events : []).find((e) => e.detail?.session)?.detail.session;
  // These alarms do not say which request or session they are about.
  if (alarm.subject === SESSION_UNRECORDED)
    return allowed ? (
      <p className="sm mb">
        <Link to="/audit" search={{ tab: "terminals" }} className="text-accent hover:underline">
          Show the terminals
        </Link>
      </p>
    ) : null;
  if (isAskedSubject(alarm.subject)) {
    const asked = alarm.subject === APPROVAL_NEEDED;
    return (
      <p className="sm mb">
        <Link to="/approvals" search={{ tab: asked ? "nodes" : "break-glass" }} className="text-accent hover:underline">
          {asked ? "Show the requests" : "Show the break-glass entries"}
        </Link>
      </p>
    );
  }
  if (!allowed || !session || !isTerminalSubject(alarm.subject)) return null;
  return (
    <p className="sm mb">
      <Link to="/audit" search={{ tab: "commands", session }} className="text-accent hover:underline">
        Show the commands of this terminal
      </Link>
    </p>
  );
}

function AlarmDrawer({ id, onClose, onSilence, onOpenSilence }: { id: string; onClose: () => void; onSilence: (a: Alarm) => void; onOpenSilence: (id: string) => void }) {
  const can = useNotificationRights().policies;
  const q = useAlarm(id);
  const ack = useAcknowledge();
  const note = useAddNote();
  const toast = useToast();
  const [text, setText] = useState("");
  const a = q.data;
  const run = (p: Promise<unknown>, done: string) =>
    p.then(
      () => {
        toast(done);
        setText("");
      },
      (e) => toast(errorText(e), "error"),
    );
  const footer =
    a && a.state === "firing" ? (
      <>
        {!a.silence && (
          <button type="button" className="btn" disabled={!can} title={can ? "Hold back this alarm's notifications for a while" : POLICY_ROLE_HINT} onClick={() => onSilence(a)}>
            <BellOff className="i" />
            Silence
          </button>
        )}
        {a.acknowledged_at ? (
          <button type="button" className="btn" disabled={ack.isPending} onClick={() => run(ack.mutateAsync({ id: a.id, note: "", undo: true }), "Acknowledgement removed")}>
            Unacknowledge
          </button>
        ) : (
          <button type="button" className="btn pri" disabled={ack.isPending} onClick={() => run(ack.mutateAsync({ id: a.id, note: text }), "Acknowledged")}>
            <Check className="i" />
            Acknowledge
          </button>
        )}
      </>
    ) : undefined;
  return (
    <Drawer open onOpenChange={(o) => !o && onClose()} title={a?.title ?? "Alarm"} sub="Alarm" footer={footer}>
      {q.isError ? (
        <ErrorNote error={q.error} />
      ) : !a ? (
        <Skeleton rows={4} />
      ) : (
        <div>
          <div className="row wrap mb" style={{ gap: 6 }}>
            <SevBadge s={a.severity} />
            <StatusBadge status={a.state} tone={STATE_FTONE[a.state]} />
            {a.acknowledged_at && <StatusBadge status="acknowledged" label={`acknowledged ${ago(a.acknowledged_at)}`} />}
            {a.silence && <SilencedMarker until={a.silence.until} reason={a.silence.reason} onOpen={() => onOpenSilence(a.silence?.silence_id ?? "")} />}
          </div>
          {a.silence?.reason && (
            <p className="hint">
              Notifications are held back until {time(a.silence.until)}: <b>{a.silence.reason}</b>
            </p>
          )}
          <dl className="dl mb">
            <dt>Subject</dt>
            <dd className={isTerminalSubject(a.subject) ? undefined : "mono"}>{subjectLabel(a.subject)}</dd>
            <dt>Value</dt>
            <dd className="mono" style={{ overflowWrap: "anywhere" }}>{value(a)}</dd>
            <dt>Fired</dt>
            <dd title={time(a.fired_at)}>{ago(a.fired_at)}</dd>
            {a.resolved_at && (
              <>
                <dt>{a.state === "ended" ? "Ended" : "Resolved"}</dt>
                <dd title={time(a.resolved_at)}>
                  {ago(a.resolved_at)}
                  {a.end_reason && ` (${a.end_reason})`}
                </dd>
              </>
            )}
          </dl>
          <TerminalLink alarm={a} />
          <h3 className="mb">Timeline</h3>
          <div className="timeline">
            {(Array.isArray(a.events) ? a.events : []).map((e, i) => (
              <div key={i} className={`ev2 ${EVENT_TONE[e.kind] ?? ""}`}>
                <b>{eventName(e.kind)}</b>
                <div className="sm muted">
                  <span title={time(e.at)}>{ago(e.at)}</span>
                  {e.actor && (
                    <>
                      {" · "}
                      <PrincipalName value={e.actor} />
                    </>
                  )}
                </div>
                {e.kind === "matched" && valueText(e.detail?.value) && (
                  <p className="mono xs select-text" style={{ whiteSpace: "pre-wrap", overflowWrap: "anywhere", margin: "2px 0 0" }}>
                    {valueText(e.detail.value)}
                  </p>
                )}
                {e.detail?.note && <p className="sm" style={{ whiteSpace: "pre-wrap", margin: "2px 0 0" }}>{e.detail.note}</p>}
                {e.detail?.reason && <p className="sm muted" style={{ margin: "2px 0 0" }}>{e.detail.reason}</p>}
              </div>
            ))}
          </div>
          <Field label="Note">
            <TextArea rows={3} maxLength={2000} value={text} onChange={(e) => setText(e.target.value)} />
          </Field>
          <button type="button" className="btn sm mt" disabled={!text.trim() || note.isPending} onClick={() => run(note.mutateAsync({ id: a.id, note: text }), "Note added")}>
            Add note
          </button>
          <AlarmNotifications alarmId={a.id} />
        </div>
      )}
    </Drawer>
  );
}

/** What a rule watches; a terminal rule also says its condition in words. */
function RuleSubject({ r }: { r: AlertRule }) {
  const text = terminalRuleText(r);
  if (text === undefined) return <span className="mono sm">{r.subject}</span>;
  return (
    <span style={{ display: "block", minWidth: 0 }}>
      <span className="sm">{subjectName(r.subject)}</span>
      <span className="xs faint trunc" style={{ display: "block", maxWidth: 320 }} title={text}>
        {text}
      </span>
    </span>
  );
}

function RulesTab() {
  const q = useAlertRules();
  const del = useDeleteRule();
  const save = useSaveRule();
  const toast = useToast();
  const [edit, setEdit] = useState<AlertRule | "new" | null>(null);
  const [deleting, setDeleting] = useState<AlertRule | null>(null);
  const columns: Column<AlertRule>[] = [
    {
      id: "on",
      header: "On",
      width: "52px",
      cell: (r) => (
        <span onClick={(e) => e.stopPropagation()}>
          <Switch
            checked={r.enabled}
            disabled={save.isPending}
            label=""
            title={r.enabled ? "Enabled: click to turn the rule off" : "Disabled: click to turn the rule on"}
            onChange={(on) =>
              save.mutate(
                { id: r.id, rule: { name: r.name, description: r.description, enabled: on, severity: r.severity, scope: r.scope, subject: r.subject, spec: r.spec } },
                { onSuccess: () => toast(on ? `${r.name} enabled` : `${r.name} disabled`), onError: (e) => toast(errorText(e), "error") },
              )
            }
          />
        </span>
      ),
    },
    {
      id: "rule",
      header: "Rule",
      sort: (r) => r.name,
      cell: (r) => (
        <span style={{ display: "block", minWidth: 0 }}>
          <b className="trunc" style={{ display: "block", maxWidth: 320 }} title={r.name}>
            {r.name}
          </b>
          {r.description && <span className="xs faint trunc" style={{ display: "block", maxWidth: 320 }}>{r.description}</span>}
        </span>
      ),
    },
    { id: "subject", header: "Subject", sort: (r) => r.subject, cell: (r) => <RuleSubject r={r} /> },
    { id: "scope", header: "Applies to", cell: (r) => <span className="sm">{r.scope?.kind ?? "—"}{r.scope?.ids?.length ? ` · ${r.scope.ids.length}` : " · all"}</span> },
    { id: "sev", header: "Severity", sort: (r) => SEV_RANK[r.severity] ?? 9, cell: (r) => <SevBadge s={r.severity} /> },
    { id: "rev", header: "Revision", hidden: true, right: true, cell: (r) => <span className="mono xs">{r.revision}</span> },
    {
      id: "act",
      header: "",
      label: "Actions",
      right: true,
      cell: (r) => (
        <span className="row" style={{ gap: 2, justifyContent: "flex-end" }} onClick={(e) => e.stopPropagation()}>
          <button type="button" className="vbtn" aria-label={`Edit ${r.name}`} onClick={() => setEdit(r)}>
            <Pencil className="i" />
          </button>
          <button type="button" className="vbtn del" aria-label={`Delete ${r.name}`} onClick={() => setDeleting(r)}>
            <Trash2 className="i" />
          </button>
        </span>
      ),
    },
  ];
  return (
    <>
      <DataTable
        rows={q.data}
        rowKey={(r) => r.id}
        columns={columns}
        noun="rules"
        storageKey="alert-rules"
        loading={q.isLoading}
        error={q.error}
        text={(r) => `${r.name} ${r.subject} ${r.description} ${terminalRuleText(r) ?? ""}`}
        placeholder="Search rules and subjects…"
        quick={{ get: (r) => r.severity, tone: (s) => SEV_FTONE[s as Severity] ?? "" }}
        facets={[
          { label: "Enabled", get: (r) => (r.enabled ? "yes" : "no") },
          { label: "Applies to", get: (r) => r.scope?.kind },
        ]}
        onRow={(r) => setEdit(r)}
        actions={
          <button type="button" className="btn sm pri" onClick={() => setEdit("new")}>
            <Plus className="i" />
            <span>Rule</span>
          </button>
        }
        empty={
          <FEmpty icon={<Siren className="i" />} title="No rules yet" action={<button type="button" className="btn sm pri" onClick={() => setEdit("new")}>New rule</button>}>
            For example: alert when a node goes offline. Start from a template.
          </FEmpty>
        }
      />
      {edit && <RuleDialog rule={edit === "new" ? null : edit} onClose={() => setEdit(null)} />}
      <Confirm
        open={!!deleting}
        onOpenChange={(o) => !o && setDeleting(null)}
        title="Delete rule"
        body={`Delete the rule "${deleting?.name ?? ""}"? It stops raising alarms; its alarms stay as history.`}
        confirmLabel="Delete"
        busy={del.isPending}
        onConfirm={() => {
          if (!deleting) return;
          del.mutateAsync(deleting.id).then(
            () => {
              toast("Rule deleted");
              setDeleting(null);
            },
            (e) => toast(errorText(e), "error"),
          );
        }}
      />
    </>
  );
}
