// Everything the command log keeps of one sent command.
import { Link } from "@tanstack/react-router";

import type { TerminalSession } from "../../api/commandLog";
import { Meta, MetaGrid } from "../feed/Feed";
import { cutText, keptUntil } from "../recordings/cast";
import { RecordingSize, WatchButton, useWatch } from "../recordings/Watch";
import { CopyIcon, Drawer, ago, bytes, duration, time } from "../ui";
import { Hint, Pill } from "../ui/forge";
import { Environments, type LogPlaces, NOT_RECORDED, Where, clientLabel } from "./cells";
import { sentResult } from "./outcome";

const nf = new Intl.NumberFormat();
const LINK = "text-accent hover:underline";

export function SentDrawer({ s, places, onClose }: { s: TerminalSession; places: LogPlaces; onClose: () => void }) {
  const { sent, outcome } = s;
  const result = sentResult(s);
  const watch = useWatch();
  return (
    <Drawer open onOpenChange={(o) => !o && onClose()} title="Sent command" sub={`${s.person || "—"} · ${time(s.started_at)}`} wide>
      <div className="space-y-3 text-sm-dense">
        <section aria-label="Command">
          <div className="mb-1 flex flex-wrap items-center gap-2 text-xs">
            <Pill tone={result.tone}>{outcome && outcome.exit_status !== null ? `Exit status ${result.label}` : result.label}</Pill>
            <span className="min-w-0 text-muted">{result.why}</span>
            {sent?.text && <CopyIcon text={sent.text} label="Copy command" className="-my-1 ml-auto" />}
          </div>
          {sent ? (
            <pre className="max-h-96 overflow-auto rounded-md border border-line bg-panel-2 px-2.5 py-2 font-mono text-xs [overflow-wrap:anywhere] whitespace-pre-wrap select-text">{sent.text || "—"}</pre>
          ) : (
            <p className="text-xs text-muted">This entry does not hold the command.</p>
          )}
        </section>
        {sent?.truncated && <Hint tone="warn">Cut short: only the first {nf.format([...sent.text].length)} characters are kept. The length and the hash below are of the whole command.</Hint>}
        <MetaGrid>
          {sent && <Meta label="Length" value={`${bytes(sent.length)}${sent.length >= 1024 ? ` (${nf.format(sent.length)} bytes)` : ""}`} />}
          {sent?.sha256 && <Meta label="SHA-256" value={sent.sha256} mono copy={sent.sha256} />}
          {sent && <Meta label="Terminal" value={sent.tty ? "Ran in a terminal (--tty)" : "No terminal"} />}
          {outcome && <Meta label="Sent to it" value={bytes(outcome.bytes_in)} />}
          {outcome && outcome.bytes_in > 0 && s.kind === "exec" && <Meta label="Input SHA-256" value={outcome.stdin_sha256 || "Not kept: a short input may be a password"} mono={!!outcome.stdin_sha256} copy={outcome.stdin_sha256} />}
          {outcome && <Meta label="Came back" value={bytes(outcome.bytes_out)} />}
          {s.recording && (
            <Meta label={sent?.tty ? "Recording" : "Output"}>
              <span className="inline-flex items-center gap-2">
                <RecordingSize s={s} />
                <WatchButton s={s} watch={watch} />
                <span className="truncate text-faint">{keptUntil(s.recording)}</span>
              </span>
            </Meta>
          )}
          {s.recording?.cut && <Meta label="Not complete" value={cutText(s.recording)} wrap />}
          <Meta label="Started" value={`${time(s.started_at)} · ${ago(s.started_at)}`} />
          <Meta label="Ended" value={s.ended_at ? time(s.ended_at) : "—"} />
          <Meta label="Took" value={duration(s.ended_at ? s.ended_at - s.started_at : null)} mono />
          <Meta label="Person" value={s.person || "—"} />
          <Meta label="From" value={s.source_ip || "—"} mono copy={s.source_ip} />
          <Meta label="Client" value={clientLabel(s.client)} />
          <Meta label={s.container ? "Container" : "Node"}>
            <Where s={s} places={places} />
          </Meta>
          <Meta label="Account" value={s.login || "—"} mono />
          <Meta label="Environment">
            <Environments list={s.environments} places={places} />
          </Meta>
          <Meta label="Login grant" copy={s.login_grant}>
            {s.login_grant ? (
              <Link to="/team" search={{ tab: "logins" }} className={`font-mono text-2xs ${LINK}`} title="Open Node logins">
                {s.login_grant}
              </Link>
            ) : (
              "None"
            )}
          </Meta>
          {s.approval && (
            <Meta label="Approval" copy={s.approval}>
              <Link to="/approvals" search={{ tab: "nodes", id: s.approval }} className={`font-mono text-2xs ${LINK}`} title="Open the request that was approved">
                {s.approval}
              </Link>
            </Meta>
          )}
          <Meta label="Session" value={s.id || "—"} mono copy={s.id} />
        </MetaGrid>
        {s.recorded ? (
          <Link to="/audit" search={{ tab: "commands", session: s.id }} className={`inline-block text-xs ${LINK}`}>
            Show the commands it started on the node
          </Link>
        ) : (
          <p className="text-xs text-faint">What it started on the node is not recorded. {NOT_RECORDED}</p>
        )}
      </div>
      {watch.dialog}
    </Drawer>
  );
}
