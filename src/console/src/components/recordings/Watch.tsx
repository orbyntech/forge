// Watching a recording (D-337): the button, and the dialog that plays it or
// shows it as text.
// It is fetched on the click and never before: each fetch is audited.
import { Download, FileText, Loader2, Play } from "lucide-react";
import { type ReactNode, Suspense, lazy, useMemo, useState } from "react";

import { useMyCapabilities } from "../../api/access";
import { ApiError } from "../../api/client";
import type { TerminalSession } from "../../api/commandLog";
import { useRecording } from "../../api/recordings";
import { errorText, useToast } from "../../app/toast";
import { downloadText } from "../../lib/download";
import { sentence, time } from "../../lib/format";
import { Button, Modal, Skeleton, bytes } from "../ui";
import { FEmpty, Hint, Pill } from "../ui/forge";
import { castName, cutText, keptUntil, parseCast } from "./cast";

const Player = lazy(() => import("./Player"));
const TextView = lazy(() => import("./TextView"));

const NO_RIGHT = "Needs the right to watch recordings (remote.replay)";

export interface Watch {
  start: (s: TerminalSession) => void;
  /** The session whose recording is being fetched. */
  busy: string | undefined;
  allowed: boolean;
  /** Put it outside a table: a click in it would be a click on the row. */
  dialog: ReactNode;
}

export function useWatch(): Watch {
  const recording = useRecording();
  const allowed = useMyCapabilities().data?.recordings_view === true;
  const toast = useToast();
  const [of, setOf] = useState<TerminalSession | null>(null);
  const [open, setOpen] = useState(false);

  const close = () => {
    recording.reset();
    setOpen(false);
    setOf(null);
  };
  const start = (s: TerminalSession) => {
    if (recording.isPending) return;
    setOf(s);
    recording.mutate(s.id, {
      onSuccess: () => setOpen(true),
      onError: (e) => {
        if (!(e instanceof ApiError && e.code === "step_up_required")) return setOpen(true);
        toast("A recording needs a verified sign-in, so it was not opened", "error");
        close();
      },
    });
  };

  return {
    start,
    allowed,
    busy: recording.isPending ? of?.id : undefined,
    dialog: open && of && <WatchDialog s={of} file={recording.data} error={recording.error} onRetry={() => start(of)} onClose={close} />,
  };
}

export function WatchButton({ s, watch }: { s: TerminalSession; watch: Watch }) {
  if (!s.recording || isEmpty(s)) return null;
  const busy = watch.busy === s.id;
  return (
    <button
      type="button"
      className="inline-flex shrink-0 items-center gap-1 rounded text-xs text-accent hover:underline focus-visible:outline-2 focus-visible:outline-accent disabled:text-faint disabled:no-underline"
      disabled={!watch.allowed || !!watch.busy}
      title={watch.allowed ? "Watching is entered in the audit log" : NO_RIGHT}
      onClick={() => watch.start(s)}
    >
      {busy ? <Loader2 aria-hidden className="size-3.5 animate-spin" /> : <Play aria-hidden className="size-3.5" />} Watch
    </button>
  );
}

/** Ended, and nothing was shown: there is nothing to watch. */
const isEmpty = (s: TerminalSession) => !!s.ended_at && s.recording?.bytes === 0 && !s.recording.cut;

/** How much is kept. */
export function RecordingSize({ s }: { s: TerminalSession }) {
  const r = s.recording;
  if (!r) return <span className="faint">—</span>;
  if (!s.ended_at && !r.cut)
    return (
      <Pill tone="acc" title="The session still runs">
        recording now
      </Pill>
    );
  if (isEmpty(s))
    return (
      <span className="xs faint" title="The screen showed nothing, for example because the connection failed">
        empty
      </span>
    );
  return (
    <span className="mono xs" title={keptUntil(r) || undefined}>
      {r.bytes ? bytes(r.bytes) : "—"}
    </span>
  );
}

/** That something is missing; the reason is in the tooltip. */
export function NotComplete({ s }: { s: TerminalSession }) {
  if (!s.recording?.cut) return null;
  return (
    <span className="text-2xs text-warn" title={cutText(s.recording)}>
      not complete
    </span>
  );
}

const NOT_SHOWN: Record<number, { title: string; text: string }> = {
  404: { title: "No recording", text: "The server has no recording of this session. It may have been deleted because its time was over." },
  409: { title: "Not played", text: "The file on the Forge server is not the one Forge wrote. What it shows cannot be trusted, so it is not played." },
};

function WatchDialog({ s, file, error, onRetry, onClose }: { s: TerminalSession; file: string | undefined; error: Error | null; onRetry: () => void; onClose: () => void }) {
  const cast = useMemo(() => (file === undefined ? undefined : parseCast(file)), [file]);
  const where = s.container ? `${s.container} on ${s.node.name}` : `${s.login ? `${s.login}@` : ""}${s.node.name || "—"}`;
  // A command without a terminal.
  const plain = !!s.sent && !s.sent.tty;
  // Output that came in one go is read, not watched.
  const [asText, setAsText] = useState(plain);
  const known = error instanceof ApiError ? NOT_SHOWN[error.status] : undefined;
  const notes = [
    s.recording ? cutText(s.recording) : "",
    s.ended_at ? "" : "The session still ran when this was opened, so it stops there.",
    cast?.endsEarly ? "The file ends in the middle of a line. Everything before it is shown." : "",
    cast?.unread ? `${cast.unread} ${cast.unread === 1 ? "line" : "lines"} of the file could not be read and ${cast.unread === 1 ? "is" : "are"} left out.` : "",
  ].filter(Boolean);

  return (
    <Modal open onOpenChange={(o) => !o && onClose()} title={plain ? "Kept output" : "Recording"} description={`${s.person || "—"} · ${where} · ${time(s.started_at)}`} width={cast ? 1080 : 520}>
      {error ? (
        <div role="alert" className="space-y-3 text-sm-dense">
          <p>
            <b>{known?.title ?? "Could not get the recording"}.</b> {known?.text}
          </p>
          <p className="text-xs text-muted">
            {known ? "Forge says: " : ""}
            {sentence(errorText(error))}
          </p>
          {!known && <Button onClick={onRetry}>Try again</Button>}
        </div>
      ) : file === undefined ? (
        <Skeleton rows={6} />
      ) : (
        <div className="space-y-2.5">
          {cast?.events.length ? (
            <>
              <div className="seg" role="group" aria-label="Show as">
                <button type="button" className={asText ? "" : "on"} aria-pressed={!asText} onClick={() => setAsText(false)}>
                  <Play aria-hidden className="size-3.5" /> Play
                </button>
                <button type="button" className={asText ? "on" : ""} aria-pressed={asText} onClick={() => setAsText(true)}>
                  <FileText aria-hidden className="size-3.5" /> Text
                </button>
              </div>
              <Suspense fallback={<Skeleton rows={10} />}>{asText ? <TextView cast={cast} plainLines={plain} /> : <Player cast={cast} plainLines={plain} />}</Suspense>
            </>
          ) : cast ? (
            <FEmpty icon={<Play className="i" />} title="Nothing to show">
              The screen showed nothing{s.ended_at ? "" : " yet"}.
            </FEmpty>
          ) : (
            <Hint tone="warn">This console cannot read the file, so it is not played. You can still download it.</Hint>
          )}
          {notes.length > 0 && (
            <ul className="space-y-0.5 text-xs text-warn">
              {notes.map((n) => (
                <li key={n}>{n}</li>
              ))}
            </ul>
          )}
          <div className="flex flex-wrap items-center gap-x-3 gap-y-1.5">
            <p className="min-w-0 flex-1 basis-64 text-xs text-faint">{plain ? "What the command printed." : "What the screen showed, not what was typed."} It can hold secrets. That you opened it is in the audit log.</p>
            <Button onClick={() => downloadText(castName(s.container || s.node.name, s.started_at), file, "application/x-asciicast")} title="An asciicast v2 file, for asciinema and other players">
              <Download className="size-4" /> Download
            </Button>
          </div>
        </div>
      )}
    </Modal>
  );
}
