// An open alarm: its facts, timeline, notes and messages. Links in emails open
// it with what the reader wants to do (`do=take`, `do=silence`).
import { Link } from "@tanstack/react-router";
import { BellOff, Check, Hand } from "lucide-react";
import { useState } from "react";

import { useMyCapabilities } from "../../api/access";
import { type Alarm, type AlarmEvent, APPROVAL_NEEDED, SESSION_UNRECORDED, isAskedSubject, isTerminalSubject, useAcknowledge, useAddNote, useAlarm } from "../../api/alerts";
import { useDeliveries } from "../../api/notifications";
import type { AlarmIntent } from "../../app/router";
import { errorText, useToast } from "../../app/toast";
import { PrincipalName } from "../PrincipalName";
import { Drawer, ErrorNote, Field, Skeleton, TextArea, ago, short, time } from "../ui";
import { StatusBadge } from "../ui/forge";
import { AlarmStateBadge, SevBadge, subjectLabel, value } from "./alarmParts";
import { CertificateLink } from "./certificateName";
import { DeliveryBadge, POLICY_ROLE_HINT, eventLabel, lastResult, useNotificationRights } from "./parts";
import { SilencedMarker } from "./SilencesTab";
import { valueText } from "./terminalRule";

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

/** What the reader of an email came to do, one press away. */
function IntentCard({ alarm: a, intent, can, busy, onTake, onSilence }: { alarm: Alarm; intent: AlarmIntent; can: boolean; busy: boolean; onTake: () => void; onSilence: () => void }) {
  const take = intent === "take";
  if (!take && a.silence) return null;
  return (
    <div className="card mb" role="group" aria-label={take ? "Take this alarm" : "Silence this alarm"} style={{ padding: 14 }}>
      <b>{!take ? "Silence this alarm?" : a.acknowledged_at ? "Somebody is already on it" : "Do you take this alarm?"}</b>
      <p className="sm muted" style={{ margin: "4px 0 10px" }}>
        {!take ? "Its messages are held back for the time you choose. The alarm stays visible here." : a.acknowledged_at ? `It was acknowledged ${ago(a.acknowledged_at)}. No reminders are sent.` : "Your team sees that you are working on it, and the reminders stop."}
      </p>
      {!take ? (
        <button type="button" className="btn pri" disabled={!can} title={can ? undefined : POLICY_ROLE_HINT} onClick={onSilence}>
          <BellOff className="i" />
          Choose how long
        </button>
      ) : (
        !a.acknowledged_at && (
          <button type="button" className="btn pri" disabled={busy} onClick={onTake}>
            <Hand className="i" />
            I’m on it
          </button>
        )
      )}
    </div>
  );
}

interface DrawerProps {
  id: string;
  /** What a link in an email asked for; shown as a question, never done by itself. */
  intent?: AlarmIntent;
  onClose: () => void;
  onSilence: (a: Alarm) => void;
  onOpenSilence: (id: string) => void;
}

/** One alarm with its timeline and messages. */
export function AlarmDrawer({ id, intent, onClose, onSilence, onOpenSilence }: DrawerProps) {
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
          {intent && a.state === "firing" && (
            <IntentCard alarm={a} intent={intent} can={can} busy={ack.isPending} onTake={() => run(ack.mutateAsync({ id: a.id, note: "" }), "Your team sees that you are on it")} onSilence={() => onSilence(a)} />
          )}
          <div className="row wrap mb" style={{ gap: 6 }}>
            <SevBadge s={a.severity} />
            <AlarmStateBadge a={a} />
            {a.acknowledged_at && <StatusBadge status="acknowledged" label={`acknowledged ${ago(a.acknowledged_at)}`} />}
            {a.silence && <SilencedMarker until={a.silence.until} reason={a.silence.reason} onOpen={() => onOpenSilence(a.silence?.silence_id ?? "")} />}
          </div>
          {a.silence?.reason && (
            <p className="hint">
              Notifications are held back until {time(a.silence.until)}: <b>{a.silence.reason}</b>
            </p>
          )}
          {a.state === "firing" && a.recovering && (
            <p className="hint">
              The problem is over since {time(a.recovering.since)}. The alarm ends at {time(a.recovering.until)} if it does not come back.
            </p>
          )}
          <dl className="dl mb">
            {a.resource?.kind === "certificate" && (
              <>
                <dt>Certificate</dt>
                <dd>
                  <CertificateLink id={a.resource.id} />
                </dd>
              </>
            )}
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
