import { BellOff, Loader2, RotateCcw, Send } from "lucide-react";
import { useState } from "react";

import { DELIVERY_LIMIT, type Delivery, type RecipientSkip, deliveryOpen, useDeliveries, useDelivery, useRetryDelivery } from "../../api/notifications";
import { errorText, useToast } from "../../app/toast";
import { Badge, CopyIcon, Drawer, ErrorNote, Mono, Skeleton, Table, Td, ago, duration, short, time } from "../ui";
import { type Column, DataTable } from "../ui/datatable";
import { FEmpty } from "../ui/forge";
import { CertificateLink } from "./certificateName";
import { CHANNEL_ROLE_HINT, DeliveryBadge, attemptText, errorHelp, eventLabel, lastResult, useNotificationRights } from "./parts";

const recipientCount = (n: number) => `${n} ${n === 1 ? "recipient" : "recipients"}`;
const SKIP_LABEL: Record<RecipientSkip, string> = { no_email: "no email", no_access: "no access", disabled: "disabled", too_many: "over the limit" };

const alarmText = (d: Pick<Delivery, "event" | "alarm_id" | "alarm_title">) => (d.event === "test" ? "Test message" : (d.alarm_title ?? (d.alarm_id ? `Alarm ${short(d.alarm_id)}` : "—")));

/** Delivery history: every message a policy sent (or tried to send) to a channel, newest first. */
export function DeliveriesTab({ onOpenAlarm, onOpenSilence }: { onOpenAlarm: (id: string) => void; onOpenSilence: (id: string) => void }) {
  const [open, setOpen] = useState<string | null>(null);
  const q = useDeliveries({});
  const list = q.data ?? [];
  const columns: Column<Delivery>[] = [
    { id: "when", header: "When", sort: (d) => -d.created_at, cell: (d) => <span className="sm" title={time(d.created_at)}>{ago(d.created_at)}</span> },
    {
      id: "alarm",
      header: "Alarm",
      sort: (d) => alarmText(d),
      cell: (d) =>
        d.alarm_id ? (
          <button
            type="button"
            className="linkbtn trunc"
            style={{ maxWidth: 260 }}
            title={alarmText(d)}
            onClick={(e) => {
              e.stopPropagation();
              onOpenAlarm(d.alarm_id ?? "");
            }}
          >
            {alarmText(d)}
          </button>
        ) : (
          <span className="muted">{alarmText(d)}</span>
        ),
    },
    { id: "event", header: "Event", cell: (d) => <span className="badge b-line">{eventLabel(d)}</span> },
    {
      id: "channel",
      header: "Channel",
      sort: (d) => d.channel_name ?? d.channel_id,
      cell: (d) => (
        <span className="trunc" style={{ display: "block", maxWidth: 200 }} title={d.channel_name ?? d.channel_id}>
          {d.channel_name ?? short(d.channel_id)}
          {d.recipients && <span className="xs muted"> · {recipientCount(d.recipients.count)}</span>}
        </span>
      ),
    },
    { id: "policy", header: "Policy", hidden: true, cell: (d) => d.policy_name ?? (d.policy_id ? short(d.policy_id) : "—") },
    {
      id: "status",
      header: "Status",
      sort: (d) => d.status,
      cell: (d) => (
        <span className="row" style={{ gap: 4 }}>
          <DeliveryBadge status={d.status} />
          {d.silence_id && <SilenceLink id={d.silence_id} after={d.after_silence} onOpen={onOpenSilence} />}
        </span>
      ),
    },
    { id: "attempts", header: "Attempts", right: true, sort: (d) => d.attempts, cell: (d) => <span className="mono xs">{d.attempts}</span> },
    {
      id: "error",
      header: "Last error",
      cell: (d) => (
        <span className="mono xs trunc" style={{ display: "block", maxWidth: 220 }} title={d.status === "cancelled" || d.status === "suppressed" ? d.detail : errorHelp(d.last_error)}>
          {(d.status === "cancelled" || d.status === "suppressed") && d.detail ? <span className="muted">{d.detail}</span> : lastResult(d)}
        </span>
      ),
    },
  ];

  return (
    <>
      <DataTable
        rows={list}
        rowKey={(d) => d.id}
        columns={columns}
        noun="deliveries"
        storageKey="alert-deliveries"
        sort="-when"
        loading={q.isLoading}
        error={q.error}
        text={(d) => `${alarmText(d)} ${d.channel_name ?? ""} ${d.policy_name ?? ""} ${d.id}`}
        placeholder="Search alarm, channel, policy…"
        quick={{ get: (d) => d.status, tone: (s) => (s === "sent" ? "ok" : s === "failed" ? "bad" : s === "pending" || s === "sending" ? "warn" : "") }}
        facets={[
          { label: "Channel", get: (d) => d.channel_name ?? short(d.channel_id) },
          { label: "Event", get: (d) => eventLabel(d) },
          { label: "Policy", get: (d) => d.policy_name ?? null },
        ]}
        onRow={(d) => setOpen(d.id)}
        empty={
          <FEmpty icon={<Send className="i" />} title="Nothing has been sent yet">
            When an alarm matches a policy, each message to a channel is recorded here with its attempts. Add a channel and a policy to start sending.
          </FEmpty>
        }
      />
      {list.length >= DELIVERY_LIMIT && <p className="xs faint mt">Showing the newest {DELIVERY_LIMIT}; final deliveries are kept for 30 days.</p>}
      {open && (
        <DeliveryDrawer
          key={open}
          id={open}
          onClose={() => setOpen(null)}
          onOpenSilence={(id) => {
            setOpen(null);
            onOpenSilence(id);
          }}
          onOpenAlarm={(id) => {
            setOpen(null);
            onOpenAlarm(id);
          }}
        />
      )}
    </>
  );
}

/** Retry for a failed delivery: re-queues it; the dispatch loop sends it within seconds. */
function RetryDelivery({ d }: { d: Pick<Delivery, "id" | "status"> }) {
  const retry = useRetryDelivery();
  const toast = useToast();
  const can = useNotificationRights().channels;
  if (d.status !== "failed") return null;
  return (
    <button
      type="button"
      className="btn pri"
      disabled={!can || retry.isPending}
      title={can ? "Send this message again" : CHANNEL_ROLE_HINT}
      onClick={() => retry.mutate(d.id, { onSuccess: () => toast("Retry queued"), onError: (e) => toast(errorText(e), "error") })}
    >
      {retry.isPending ? <Loader2 className="i animate-spin" /> : <RotateCcw className="i" />}
      Retry
    </button>
  );
}

function DeliveryDrawer({ id, onClose, onOpenAlarm, onOpenSilence }: { id: string; onClose: () => void; onOpenAlarm: (id: string) => void; onOpenSilence: (id: string) => void }) {
  const q = useDelivery(id);
  const d = q.data;
  return (
    <Drawer open onOpenChange={(o) => !o && onClose()} title="Delivery" wide footer={d && d.status === "failed" ? <RetryDelivery d={d} /> : undefined}>
      {q.isLoading ? (
        <Skeleton rows={4} />
      ) : q.isError || !d ? (
        <ErrorNote error={q.error ?? "The delivery could not be loaded."} />
      ) : (
        <div className="space-y-4">
          <div className="flex flex-wrap items-center gap-2">
            <DeliveryBadge status={d.status} />
            <Badge>{eventLabel(d)}</Badge>
            {deliveryOpen(d) && <span className="text-xs text-muted">Not final yet; this view refreshes.</span>}
          </div>
          {d.status === "cancelled" && (
            <p className="rounded-md bg-panel-2 px-3 py-2 text-sm-dense">
              <span className="font-medium">Cancelled:</span> {d.detail ?? "no reason recorded"}
            </p>
          )}
          {(d.status === "suppressed" || d.after_silence) && (
            <p className="rounded-md bg-panel-2 px-3 py-2 text-sm-dense">
              {d.status === "suppressed" ? (
                <>
                  <span className="font-medium">Held back by a silence</span>
                  {d.detail ? `: ${d.detail}` : "."} When it ends, a message is sent if the alarm still fires.
                </>
              ) : (
                <span className="font-medium">Sent after a silence ended; it stands for the messages the silence held back.</span>
              )}{" "}
              {d.silence_id && (
                <button type="button" className="rounded text-accent hover:underline" onClick={() => onOpenSilence(d.silence_id ?? "")}>
                  Open silence
                </button>
              )}
            </p>
          )}
          <dl className="grid grid-cols-[120px_minmax(0,1fr)] gap-y-1 text-sm-dense">
            <dt className="text-muted">Alarm</dt>
            <dd className="min-w-0 truncate">
              {d.alarm_id ? (
                <button type="button" className="max-w-full truncate rounded text-accent hover:underline" onClick={() => onOpenAlarm(d.alarm_id ?? "")}>
                  {alarmText(d)}
                </button>
              ) : (
                alarmText(d)
              )}
            </dd>
            {d.resource && (
              <>
                <dt className="text-muted">Resource</dt>
                <dd className="min-w-0 truncate">
                  {d.resource.kind} {d.resource.kind === "certificate" ? <CertificateLink id={d.resource.id} /> : <Mono>{short(d.resource.id)}</Mono>}
                </dd>
              </>
            )}
            <dt className="text-muted">Channel</dt>
            <dd className="min-w-0 truncate">{d.channel_name ?? short(d.channel_id)}</dd>
            <dt className="text-muted">Policy</dt>
            <dd className="min-w-0 truncate">{d.policy_name ?? (d.policy_id ? short(d.policy_id) : "—")}</dd>
            {d.recipients && (
              <>
                <dt className="text-muted">Recipients</dt>
                <dd className="min-w-0">
                  {recipientCount(d.recipients.count)}
                  {d.recipients.to.length > 0 && <div className="break-all font-mono text-2xs">{d.recipients.to.join(", ")}</div>}
                  {d.recipients.skipped.length > 0 && (
                    <div className="text-xs text-muted">
                      Skipped:{" "}
                      {d.recipients.skipped
                        .map((s) => `${short(s.user_id)} (${SKIP_LABEL[s.reason] ?? s.reason})`)
                        .join(", ")}
                    </div>
                  )}
                </dd>
              </>
            )}
            {d.message_id && (
              <>
                <dt className="text-muted">Message ID</dt>
                <dd className="flex min-w-0 items-center gap-1" title="Search the mailbox or the mail server's log for it when a sent email did not arrive.">
                  <span className="truncate font-mono text-xs">{d.message_id}</span>
                  <CopyIcon text={d.message_id} label="Copy message ID" />
                </dd>
              </>
            )}
            <dt className="text-muted">Created</dt>
            <dd>{time(d.created_at)}</dd>
            <dt className="text-muted">Finished</dt>
            <dd>{time(d.finished_at)}</dd>
            {deliveryOpen(d) && d.next_attempt_at !== undefined && (
              <>
                <dt className="text-muted">Next attempt</dt>
                <dd title={time(d.next_attempt_at)}>{ago(d.next_attempt_at)}</dd>
              </>
            )}
            {(d.last_error || d.last_http_status !== undefined) && (
              <>
                <dt className="text-muted">Last error</dt>
                <dd className="min-w-0 break-words">{attemptText({ http_status: d.last_http_status, error: d.last_error })}</dd>
              </>
            )}
            <dt className="text-muted">Delivery id</dt>
            <dd className="flex min-w-0 items-center gap-1">
              <span className="min-w-0 truncate font-mono text-xs select-all" title="Sent to the receiver as X-Forge-Delivery">
                {d.id}
              </span>
              <CopyIcon text={d.id} label="Copy delivery id" />
            </dd>
          </dl>
          <div>
            <h3 className="mb-2 text-xs font-semibold text-muted uppercase">Attempts</h3>
            {d.attempts.length === 0 ? (
              <p className="text-sm-dense text-muted">{deliveryOpen(d) ? "No attempt yet; the first one is waiting to run." : "No attempt was made."}</p>
            ) : (
              <div className="rounded-md border border-line">
                <Table head={["#", "Time", "Result", "HTTP", "Error", "Duration"]}>
                  {d.attempts.map((a) => (
                    <tr key={a.number}>
                      <Td className="font-mono text-2xs tabular-nums">{a.number}</Td>
                      <Td className="text-xs whitespace-nowrap" title={time(a.at)}>
                        {ago(a.at)}
                      </Td>
                      <Td>
                        <Badge tone={a.ok ? "ok" : "bad"}>{a.ok ? "sent" : "failed"}</Badge>
                      </Td>
                      <Td className="font-mono text-2xs tabular-nums">{a.http_status ?? "—"}</Td>
                      <Td className="text-xs" title={errorHelp(a.error)}>
                        {a.error ? <Mono>{a.error}</Mono> : "—"}
                      </Td>
                      <Td className="font-mono text-2xs whitespace-nowrap tabular-nums">{duration(a.duration_ms)}</Td>
                    </tr>
                  ))}
                </Table>
              </div>
            )}
          </div>
        </div>
      )}
    </Drawer>
  );
}

/** Link from a delivery to the silence that held it back, or that it follows. */
function SilenceLink({ id, after, onOpen }: { id: string; after: boolean; onOpen: (id: string) => void }) {
  return (
    <button
      type="button"
      className="ml-1 inline-flex items-center gap-0.5 rounded align-middle text-xs text-muted hover:text-accent hover:underline"
      title={after ? "Sent after this silence ended" : "Held back by this silence"}
      aria-label={after ? "Open the silence this message follows" : "Open the silence that held this back"}
      onClick={(e) => {
        e.stopPropagation();
        onOpen(id);
      }}
    >
      <BellOff className="size-3.5" />
      {after ? "after silence" : "silence"}
    </button>
  );
}
