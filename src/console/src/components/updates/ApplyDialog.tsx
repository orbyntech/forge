import { CheckCircle2, CircleArrowUp, Loader2, ShieldCheck } from "lucide-react";
import { useEffect, useState } from "react";

import { get } from "../../api/client";
import { FORGE_BUSY_STATES, type ForgeRelease, type ForgeUpdateState, type ForgeUpdateStatus, useApplyForgeUpdate } from "../../api/hooks";
import { useStepUp } from "../../app/stepUp";
import { errorText, useToast } from "../../app/toast";
import { Button, Field, Input, Modal } from "../ui";

const STAGES: { state: ForgeUpdateState; label: string }[] = [
  { state: "downloading", label: "Download" },
  { state: "verifying", label: "Verify signature and checksums" },
  { state: "installing", label: "Back up and install" },
  { state: "restarting", label: "Restart" },
];

/** Confirms an update of Forge, then follows it until the new version answers. */
export function ApplyDialog({
  open,
  onOpenChange,
  status,
  release,
  current,
  follow,
  batch,
  linuxCount,
}: {
  open: boolean;
  onOpenChange: (o: boolean) => void;
  status: ForgeUpdateStatus | undefined;
  release: ForgeRelease;
  current: string;
  follow: boolean;
  batch: number;
  linuxCount: number;
}) {
  const toast = useToast();
  const { ensureMfa } = useStepUp();
  const apply = useApplyForgeUpdate();
  const [typed, setTyped] = useState("");
  const [waiting, setWaiting] = useState<string>();
  const [reconnected, setReconnected] = useState(false);
  const [preparing, setPreparing] = useState(false);
  const [attempted, setAttempted] = useState(false);
  const running = !!waiting;
  // While the update is followed, a server that does not answer is restarting.
  const state = running && status && status.error_status !== null ? "restarting" : (status?.state ?? "idle");
  // Only this dialog's own failure; an earlier one must not block another try.
  const failed = attempted && !running && state === "failed";

  // After the request, wait for the new version to answer, then reload onto its UI.
  useEffect(() => {
    if (!waiting) return;
    let stop = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const tick = async () => {
      try {
        const v = await get<{ version?: string }>("/api/version");
        if (v?.version === waiting) {
          setReconnected(true);
          toast(`Forge updated to ${waiting}${follow ? "; agents follow in batches" : ""}`);
          timer = setTimeout(() => window.location.reload(), 1500);
          return;
        }
      } catch {
        /* restarting: the server is briefly unavailable */
      }
      if (!stop) timer = setTimeout(() => void tick(), 2000);
    };
    void tick();
    return () => {
      stop = true;
      if (timer) clearTimeout(timer);
    };
  }, [waiting, follow, toast]);

  useEffect(() => {
    if (waiting && state === "failed") setWaiting(undefined);
  }, [waiting, state]);

  const start = async () => {
    setPreparing(true);
    try {
      const ok = await ensureMfa("Updating Forge needs an MFA-verified sign-in.");
      if (!ok) return;
      await apply.mutateAsync({ version: release.version, agents: follow ? "rollout" : "none", ...(follow ? { batch } : {}) });
      setWaiting(release.version);
      setAttempted(true);
    } catch (e) {
      toast(errorText(e), "error");
    } finally {
      setPreparing(false);
    }
  };

  const close = (o: boolean) => {
    if (!o && (preparing || (running && !reconnected && state !== "failed"))) return;
    onOpenChange(o);
    if (!o) {
      setTyped("");
      setAttempted(false);
      apply.reset();
    }
  };

  const stageIdx = STAGES.findIndex((x) => x.state === state);

  return (
    <Modal open={open} onOpenChange={close} title={`Update Forge to ${release.version}?`} description={`You run ${current || "—"}. Upgrades only; you can't go back from the console.`} wide>
      {running || failed ? (
        <div className="space-y-3 text-sm-dense">
          <ol className="space-y-1">
            {STAGES.map((st, i) => {
              const done = reconnected || (stageIdx >= 0 && i < stageIdx);
              const now = !reconnected && i === stageIdx && state !== "failed";
              return (
                <li key={st.state} className={`flex items-center gap-2 ${done ? "text-ok" : now ? "text-accent" : "text-faint"}`}>
                  {done ? <CheckCircle2 className="size-3.5" /> : now ? <Loader2 className="size-3.5 animate-spin" /> : <span className="inline-block size-3.5 rounded-full border border-line" />}
                  {st.label}
                </li>
              );
            })}
            <li className={`flex items-center gap-2 ${reconnected ? "text-ok" : state === "restarting" ? "text-accent" : "text-faint"}`}>
              {reconnected ? <CheckCircle2 className="size-3.5" /> : state === "restarting" ? <Loader2 className="size-3.5 animate-spin" /> : <span className="inline-block size-3.5 rounded-full border border-line" />}
              Reconnect to {release.version}
            </li>
            {follow && (
              <li className="flex items-center gap-2 text-faint">
                <span className="inline-block size-3.5 rounded-full border border-line" />
                Roll agents out to {linuxCount} Linux node{linuxCount === 1 ? "" : "s"} (progress shows under Agents after the reload)
              </li>
            )}
          </ol>
          {state === "failed" ? (
            <p role="alert" className="rounded-md bg-bad-soft px-3 py-2 text-xs text-bad">
              Update failed{status?.message ? `: ${status.message}` : ""}. The previous version is still running.
            </p>
          ) : (
            <p className="text-xs text-muted">{reconnected ? "Reloading onto the new version…" : (status?.message ?? "Working… the page reloads when the new version answers.")}</p>
          )}
          <div className="flex justify-end">
            <Button onClick={() => close(false)} disabled={!reconnected && state !== "failed"}>
              Close
            </Button>
          </div>
        </div>
      ) : (
        <form
          className="space-y-3 text-sm-dense"
          onSubmit={(e) => {
            e.preventDefault();
            if (typed.trim() === release.version) void start();
          }}
        >
          <div className="rounded-md border border-line px-3 py-2 text-xs text-muted">
            <div className="mb-1 flex items-center gap-1.5 font-medium text-fg">
              <ShieldCheck className="size-3.5 text-ok" /> What happens
            </div>
            <ol className="list-decimal space-y-0.5 pl-4">
              <li>Download {release.version} and check it against the release's signed checksums.</li>
              <li>Try the new version against your configuration and database migrations.</li>
              <li>Back up the database to the data directory's backups folder.</li>
              <li>Install, keep the current version as a fallback, and restart. The console is offline for a few seconds; nodes keep running.</li>
              <li>If the new version fails to start three times, the previous one is restored automatically.</li>
              {follow ? (
                <li>
                  Then update agents on {linuxCount} Linux node{linuxCount === 1 ? "" : "s"} in batches of {batch}, canary first. A node that doesn't reconnect rolls back and stops the
                  rollout.
                  {!!status?.protected_nodes.length && <b className="text-warn"> Protected environments are included: {status.protected_nodes.join(", ")}.</b>}
                </li>
              ) : (
                <li>Agents are not touched.</li>
              )}
            </ol>
          </div>
          <Field label={`Type ${release.version} to confirm`}>
            <Input autoFocus value={typed} onChange={(e) => setTyped(e.target.value)} placeholder={release.version} spellCheck={false} autoComplete="off" className="font-mono" />
          </Field>
          <div className="flex justify-end gap-2">
            <Button type="button" variant="ghost" onClick={() => close(false)} disabled={preparing}>
              Cancel
            </Button>
            <Button type="submit" variant="primary" disabled={typed.trim() !== release.version || preparing || FORGE_BUSY_STATES.includes(state)}>
              {preparing ? <Loader2 className="size-4 animate-spin" /> : <CircleArrowUp className="size-4" />} Update now
            </Button>
          </div>
        </form>
      )}
    </Modal>
  );
}
