// What a held terminal shows in place of the shell (D-336): the question of a
// rule, and then that somebody else has to decide.
import { Hourglass, Loader2, MessageSquareText, Siren, UserCheck } from "lucide-react";
import { type ReactNode, useState } from "react";

import { type RemoteRequest, useCancelRequest, useMyRequests, useRemoteRequest } from "../../api/remoteRequests";
import { errorText } from "../../app/toast";
import { sentence } from "../../lib/format";
import { useForm } from "../../lib/useForm";
import { RequestLink } from "../approvals/parts";
import { LONGEST_REASON, leftText, minutesText, needText } from "../approvals/requests";
import { useNow } from "../jobMeta";
import { Button, Field, Input, Select, ago, time } from "../ui";
import { Hint } from "../ui/forge";
import { type Held, type Hold, type HoldAnswer, type HoldForm, SHELL_MINUTES, emptyHoldForm, holdAnswer, holdProblem, liveRequest } from "./hold";

/** The shell that is held. */
interface Place {
  server: string;
  login: string;
  container?: string;
}

interface Props {
  hold: Hold;
  place: Place;
  onAnswer: (a: HoldAnswer) => void;
  /** Starts again to use break-glass; missing where that is not allowed. */
  onBreakGlass?: () => void;
}

export function HeldPane({ hold, place, onAnswer, onBreakGlass }: Props) {
  return (
    <div className="absolute inset-0 z-10 overflow-y-auto bg-panel text-fg">
      <div className="mx-auto w-full max-w-xl space-y-3 p-4 text-sm-dense">{hold.phase === "held" ? <Question held={hold} place={place} onAnswer={onAnswer} /> : <Waits hold={hold} onBreakGlass={onBreakGlass} />}</div>
    </div>
  );
}

function Heading({ icon, children }: { icon: ReactNode; children: ReactNode }) {
  return (
    <h2 className="flex min-w-0 items-start gap-2 font-medium [&_svg]:mt-0.5 [&_svg]:size-4 [&_svg]:shrink-0">
      {icon}
      <span className="min-w-0 [overflow-wrap:anywhere]">{children}</span>
    </h2>
  );
}

/** The rules by name, unless the message names all of them already. */
function Rules({ rules, message }: { rules: string[]; message: string }) {
  if (rules.every((r) => message.includes(r))) return null;
  return (
    <p className="min-w-0 text-xs text-muted [overflow-wrap:anywhere]">
      {rules.length === 1 ? "Rule" : "Rules"}: <span className="text-fg">{rules.join(", ")}</span>
    </p>
  );
}

function Question({ held, place, onAnswer }: { held: Held; place: Place; onAnswer: (a: HoldAnswer) => void }) {
  const [form, set] = useForm<HoldForm>(emptyHoldForm);
  const [glass, setGlass] = useState(held.glass === true && held.breakGlass);
  const [another, setAnother] = useState(false);
  const [sent, setSent] = useState(false);
  const approval = held.needs === "approval";
  const mine = useMyRequests(approval);
  const [opened] = useState(() => Date.now());
  const live = approval && !another ? liveRequest(mine.data ?? [], place, opened) : null;
  const problem = holdProblem(held, form, glass);

  const answer = (a: HoldAnswer) => {
    setSent(true);
    onAnswer(a);
  };

  if (approval && mine.isLoading && !glass)
    return (
      <p className="flex items-center gap-2 text-muted">
        <Loader2 aria-hidden className="size-4 animate-spin" /> Looking for a request you made before…
      </p>
    );

  if (live && !glass)
    return (
      <>
        <Heading icon={<UserCheck className={live.status === "approved" ? "text-ok" : "text-warn"} />}>{live.status === "approved" ? "Your request was approved" : "You asked for this already"}</Heading>
        <EarlierRequest r={live} />
        <div className="flex flex-wrap items-center gap-2">
          <Button variant="primary" autoFocus disabled={sent} onClick={() => answer(holdAnswer(held, { reason: "", minutes: live.minutes ?? form.minutes }, false))}>
            {sent && <Loader2 className="size-4 animate-spin" />}
            {live.status === "approved" ? "Open the shell" : "Wait for the approval"}
          </Button>
          <Button variant="ghost" disabled={sent} onClick={() => setAnother(true)}>
            Ask for another time
          </Button>
          {held.breakGlass && <GlassButton disabled={sent} onClick={() => setGlass(true)} />}
        </div>
      </>
    );

  return (
    <form
      className="space-y-3"
      onSubmit={(e) => {
        e.preventDefault();
        if (!problem && !sent) answer(holdAnswer(held, form, glass));
      }}
    >
      <Heading icon={glass ? <Siren className="text-bad" /> : approval ? <UserCheck className="text-warn" /> : <MessageSquareText className="text-accent" />}>{glass ? "Go past the approval" : held.message}</Heading>
      <Rules rules={held.rules} message={glass ? "" : held.message} />
      {glass && (
        <Hint tone="bad" icon={<Siren className="i" />}>
          Break-glass is for emergencies. It raises a <b>critical alarm</b> that names you and stays open until somebody else has reviewed what you did.
        </Hint>
      )}
      <Field label={held.reasonRequired || glass ? "Reason" : "Reason (optional)"} hint={glass ? "Whoever reviews it reads this." : approval ? "The person who decides reads it. It is kept in the audit log." : "It is kept in the audit log."}>
        <Input autoFocus value={form.reason} onChange={(e) => set({ reason: e.target.value })} placeholder={glass ? "The shop is down" : "Ticket, or what you are going to do"} maxLength={LONGEST_REASON} />
      </Field>
      {approval && !glass && (
        <Field label="Time you need" hint="The shell closes when it is over. It counts from when the shell opens.">
          <Select aria-label="Time you need" value={String(form.minutes)} onChange={(e) => set({ minutes: Number(e.target.value) })}>
            {SHELL_MINUTES.map((m) => (
              <option key={m} value={m}>
                {minutesText(m)}
              </option>
            ))}
          </Select>
        </Field>
      )}
      <div className="flex flex-wrap items-center gap-2">
        {glass && (
          <Button variant="ghost" disabled={sent} onClick={() => setGlass(false)}>
            Back
          </Button>
        )}
        <Button type="submit" variant={glass ? "danger" : "primary"} disabled={!!problem || sent} title={problem ?? undefined}>
          {sent && <Loader2 className="size-4 animate-spin" />}
          {glass ? "Use break-glass and open the shell" : approval ? "Ask for approval" : "Continue"}
        </Button>
        {held.breakGlass && !glass && <GlassButton disabled={sent} onClick={() => setGlass(true)} />}
      </div>
    </form>
  );
}

function GlassButton({ onClick, disabled }: { onClick: () => void; disabled?: boolean }) {
  return (
    <Button variant="ghost" className="ml-auto text-xs" disabled={disabled} onClick={onClick} title="Goes past the approval in an emergency; you are asked once more">
      Use break-glass…
    </Button>
  );
}

function EarlierRequest({ r }: { r: RemoteRequest }) {
  const now = useNow(true);
  return (
    <p className="text-muted">
      For {minutesText(r.minutes ?? 0)}, <span title={time(r.created_at)}>{ago(r.created_at)}</span>
      {r.reason && (
        <>
          , with the reason <bdi className="text-fg [overflow-wrap:anywhere]">{r.reason}</bdi>
        </>
      )}
      .{" "}
      {r.status === "approved" ? "Open it within" : "It still waits for an answer, for"} <span className="font-mono text-xs tabular-nums">{leftText(r.expires_at, now)}</span>. <RequestLink id={r.id} />
    </p>
  );
}

function Waits({ hold, onBreakGlass }: { hold: Extract<Hold, { phase: "waiting" }>; onBreakGlass?: () => void }) {
  const now = useNow(true);
  const r = useRemoteRequest(hold.request || undefined).data;
  const cancel = useCancelRequest();
  const groups = [...new Set((r?.needs ?? []).flatMap((n) => (n.group ? [needText(n)] : [])))];

  return (
    <>
      <Heading icon={<Hourglass className="text-warn" />}>Waiting for an approval</Heading>
      <p className="text-muted">
        People with the right to approve on {r?.node?.name ?? "this node"} can see your request{groups.length > 0 && `; it needs ${groups.join(" and ")}`}. The shell opens here once it is approved.
      </p>
      <p className="flex flex-wrap gap-x-4 gap-y-1 text-xs text-muted" role="status">
        <span>
          <b className="font-mono tabular-nums text-fg">{hold.approved}</b> of <b className="font-mono tabular-nums text-fg">{hold.needed}</b> approved
        </span>
        <span title={hold.expiresAt ? time(hold.expiresAt) : undefined}>
          Time left <b className="font-mono tabular-nums text-fg">{leftText(hold.expiresAt, now)}</b>
        </span>
      </p>
      <p className="text-xs text-faint">You can close this terminal: the request stays open. Open the same shell again to go on with it.</p>
      {cancel.isError && (
        <p role="alert" className="text-xs text-bad">
          {sentence(errorText(cancel.error))}
        </p>
      )}
      <div className="flex flex-wrap items-center gap-2">
        <Button disabled={!hold.request || cancel.isPending || cancel.isSuccess} onClick={() => cancel.mutate(hold.request)}>
          {cancel.isPending && <Loader2 className="size-4 animate-spin" />}
          Take it back
        </Button>
        {hold.request && <RequestLink id={hold.request} />}
        {onBreakGlass && <GlassButton onClick={onBreakGlass} />}
      </div>
    </>
  );
}
