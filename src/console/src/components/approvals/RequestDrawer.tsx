// One request on a node (D-336): everything somebody needs to judge it, and
// the decision. The command and the reason are another person's text.
import { Link } from "@tanstack/react-router";
import { Check, Loader2, TriangleAlert, X } from "lucide-react";
import { useState } from "react";

import { useMyCapabilities } from "../../api/access";
import { useMe } from "../../api/hooks";
import { type RemoteRequest, useCancelRequest, useDecideRequest, useRemoteRequest } from "../../api/remoteRequests";
import { useApprovalTimes } from "../../api/remoteRules";
import { errorText, useToast } from "../../app/toast";
import { sentence } from "../../lib/format";
import { Meta, MetaGrid } from "../feed/Feed";
import { useNow } from "../jobMeta";
import { GranteeLink } from "../team/LoginFindings";
import { Drawer, ErrorNote, Input, Skeleton, ago, bytes, time } from "../ui";
import { FEmpty, Hint } from "../ui/forge";
import { NodeLink, Protected, RequestStatus, WholeCommand } from "./parts";
import { LONGEST_REASON, afterApproval, approvedText, isShellRequest, leftText, minutesText, needText, oneLine, requestTitle, statusAt } from "./requests";

export function RequestDrawer({ id, onClose }: { id: string; onClose: () => void }) {
  const q = useRemoteRequest(id);
  const now = useNow(true);
  const r = q.data;
  const status = r ? statusAt(r, now) : "";
  const me = useMe().data?.user?.id;

  return (
    <Drawer open onOpenChange={(o) => !o && onClose()} title={r ? requestTitle(r) : "Request"} sub={r ? `Asked for by ${r.requester.name}, ${ago(r.created_at)}` : undefined} wide footer={r && status === "pending" ? <Decide r={r} own={r.requester.id === me} /> : undefined}>
      {q.isPending ? (
        <Skeleton rows={6} />
      ) : q.isError ? (
        <ErrorNote error={q.error} />
      ) : r ? (
        <Details r={r} status={status} now={now} />
      ) : (
        <FEmpty title="No such request">It does not exist, or it is on a node where you may not approve.</FEmpty>
      )}
    </Drawer>
  );
}

function Details({ r, status, now }: { r: RemoteRequest; status: string; now: number }) {
  const history = useMyCapabilities().data?.history_view === true;
  const use = useApprovalTimes().data?.use_minutes ?? null;
  const pending = status === "pending";

  return (
    <div className="space-y-3 text-sm-dense">
      <div className="flex min-w-0 flex-wrap items-center gap-x-3 gap-y-1">
        <RequestStatus status={status} />
        {r.protected && <Protected />}
        {(pending || status === "approved") && (
          <span className="text-xs text-muted" title={time(r.expires_at)}>
            {pending ? "Ends without an answer in" : "Must be used within"} <b className="font-mono tabular-nums text-fg">{leftText(r.expires_at, now)}</b>
          </span>
        )}
      </div>

      {r.unusual_characters && (
        <Hint tone="bad" icon={<TriangleAlert className="i" />}>
          <b>This command is not what it seems at first.</b> It holds characters that cannot be seen, or letters that look like others. Hidden ones are written out, such as <code className="font-mono">{"\\u{202e}"}</code>. Read it letter by letter, or deny it.
        </Hint>
      )}
      {r.command !== null && <WholeCommand text={r.command} />}
      {r.tty && <Hint tone="warn">It runs in a terminal: what is typed into it later is not part of this approval.</Hint>}
      {pending && isShellRequest(r) && <Hint tone="warn">A shell: any command can be typed in it, and nobody is asked again until it closes.</Hint>}

      <MetaGrid>
        <Meta label="Person">
          <GranteeLink who={r.requester} />
        </Meta>
        <Meta label="Reason" wrap>
          {r.reason ? <bdi>{r.reason}</bdi> : <span className="text-warn">None given</span>}
        </Meta>
        <Meta label="Node">
          <NodeLink node={r.node} />
        </Meta>
        <Meta label="Environments" wrap value={r.environments.map((e) => e.name).join(", ") || "None"} />
        {r.kind !== "extension" && <Meta label="Account" value={r.account || (r.container ? "The container's own user" : "—")} mono={!!r.account} />}
        {r.container && <Meta label="Container" value={r.container} mono copy={r.container} />}
        {r.minutes !== null && <Meta label="Time" value={minutesText(r.minutes)} />}
        {r.stdin_bytes > 0 && <Meta label="Piped input" value={`${bytes(r.stdin_bytes)}, approved with the command. Forge does not show it.`} wrap />}
        {r.stdin_sha256 && <Meta label="Input SHA-256" value={r.stdin_sha256} mono copy={r.stdin_sha256} />}
        {r.command_sha256 && <Meta label="Command SHA-256" value={r.command_sha256} mono copy={r.command_sha256} />}
        <Meta label="Asked" value={`${time(r.created_at)} · ${ago(r.created_at)}`} />
        {r.used_at && <Meta label="Used" value={`${time(r.used_at)} · ${ago(r.used_at)}`} />}
        {r.session && !r.session.startsWith("assignment:") && (
          <Meta label="Session" copy={r.session}>
            {history ? (
              <Link to="/audit" search={{ tab: r.command === null ? "commands" : "sent", session: r.session }} className="font-mono text-2xs text-accent hover:underline">
                {r.session}
              </Link>
            ) : (
              <span className="font-mono text-2xs">{r.session}</span>
            )}
          </Meta>
        )}
      </MetaGrid>

      <section aria-label="Approvals">
        <h3 className="mb-1 text-xs font-semibold">{approvedText(r)}</h3>
        <ul className="space-y-1 text-xs">
          {r.needs.map((n, i) => (
            <li key={`${n.rule}-${i}`} className="min-w-0 text-muted [overflow-wrap:anywhere]">
              <span className="text-fg">{n.rule || "A rule"}</span> asks for {needText(n)}
            </li>
          ))}
          {r.decisions.map((d, i) => (
            <li key={`${d.by.id}-${i}`} className="flex min-w-0 items-start gap-1.5">
              {d.approve ? <Check aria-hidden className="mt-0.5 size-3.5 shrink-0 text-ok" /> : <X aria-hidden className="mt-0.5 size-3.5 shrink-0 text-bad" />}
              <span className="min-w-0 [overflow-wrap:anywhere]">
                <b>{d.by.name}</b> {d.approve ? "approved" : "denied"} it{" "}
                <span className="text-muted" title={time(d.at)}>
                  {ago(d.at)}
                </span>
                {d.note && (
                  <>
                    : <bdi>{d.note}</bdi>
                  </>
                )}
              </span>
            </li>
          ))}
        </ul>
      </section>

      {pending && r.yours && (
        <section aria-label="What happens" className="text-xs text-muted">
          <h3 className="mb-1 font-semibold text-fg">After the last approval</h3>
          <ul className="list-disc space-y-0.5 pl-4">
            {afterApproval(r, use).map((l) => (
              <li key={l}>{l}</li>
            ))}
            <li>One "no" ends the request.</li>
          </ul>
        </section>
      )}
    </div>
  );
}

/** The buttons, or why there are none. */
function Decide({ r, own }: { r: RemoteRequest; own: boolean }) {
  const decide = useDecideRequest();
  const cancel = useCancelRequest();
  const toast = useToast();
  const [note, setNote] = useState("");
  const pressed = decide.isPending ? decide.variables.approve : null;

  if (own)
    return (
      <>
        <span className="grow xs muted">Somebody else has to decide your request.</span>
        <button type="button" className="btn" disabled={cancel.isPending} onClick={() => cancel.mutate(r.id, { onSuccess: () => toast("Request taken back"), onError: (e) => toast(sentence(errorText(e)), "error") })}>
          {cancel.isPending && <Loader2 className="i animate-spin" />}
          Take it back
        </button>
      </>
    );
  if (!r.yours) return <span className="grow xs muted">{sentence(r.not_yours) || "You cannot decide this."}</span>;

  const send = (approve: boolean) =>
    decide.mutate(
      { id: r.id, approve, note: oneLine(note) },
      {
        onSuccess: (now) => toast(!approve ? "Request denied" : now?.status === "pending" ? "Approved. It needs another approval" : "Request approved"),
        onError: (e) => toast(sentence(errorText(e)), "error"),
      },
    );

  return (
    <>
      <Input aria-label="Note (optional)" className="min-w-0 flex-1" placeholder={`Note for ${r.requester.name} (optional)`} value={note} onChange={(e) => setNote(e.target.value)} maxLength={LONGEST_REASON} />
      <button type="button" className="btn" disabled={decide.isPending} onClick={() => send(false)}>
        {pressed === false && <Loader2 className="i animate-spin" />}
        Deny
      </button>
      <button type="button" className="btn pri" disabled={decide.isPending} onClick={() => send(true)}>
        {pressed === true && <Loader2 className="i animate-spin" />}
        Approve
      </button>
    </>
  );
}
