// Process action dialogs (moved from the old htop panel): a signal, End task or
// End process confirmation with the child-process option, and the nice value
// (Linux) or priority class (Windows). The server asks for MFA step-up; the
// node refuses protected processes and reused PIDs (D-080).
import { useState } from "react";

import { useSetProcessPriority, useSignalProcess, type Proc } from "../../../api/processes";
import { errorText, useToast } from "../../../app/toast";
import { Button, Confirm, Field, Input, Modal, Select, Switch } from "../../ui";

/** The menu label of each signal the agent offers. */
export const SIGNAL_LABEL: Record<string, string> = { term: "Send SIGTERM", kill: "Send SIGKILL", hup: "Send SIGHUP", int: "Send SIGINT" };
const CLASS_LABEL: Record<string, string> = {
  idle: "Idle",
  below_normal: "Below normal",
  normal: "Normal",
  above_normal: "Above normal",
  high: "High",
};

/** A pending signal: the process, the signal and whether children are included. */
export interface PendingSignal {
  proc: Proc;
  signal: string;
  tree: boolean;
}

/** Signal or End task / End process confirmation, with the tree option. */
export function SignalDialog({ pending, windows, onClose, onDone, serverId }: { pending: PendingSignal; windows: boolean; onClose: () => void; onDone: () => void; serverId: string }) {
  const toast = useToast();
  const [tree, setTree] = useState(pending.tree);
  const p = pending.proc;
  const m = useSignalProcess(serverId, {
    onSuccess: (r) => {
      const n = r.affected?.length ?? 1;
      toast(windows ? `${pending.signal === "kill" ? "Ended" : "Asked to close"} ${n === 1 ? p.name : `${n} processes`}` : `Sent SIG${pending.signal.toUpperCase()} to ${n === 1 ? p.name : `${n} processes`}`);
      onDone();
    },
    onError: (e) => toast(errorText(e), "error"),
  });
  const title = windows ? (pending.signal === "kill" ? (tree ? "End process tree" : "End process") : "End task") : `Send SIG${pending.signal.toUpperCase()}`;
  return (
    <Confirm
      open
      onOpenChange={(o) => !o && onClose()}
      title={title}
      confirmLabel={title}
      busy={m.isPending}
      onConfirm={() => m.mutate({ pid: p.pid, body: { start_time: p.started, signal: pending.signal, tree } })}
      body={
        <div className="space-y-3">
          <p>
            <span className="font-mono text-fg">{p.name}</span> (PID {p.pid}, {p.user || "unknown user"})
          </p>
          <p className="truncate font-mono text-xs text-faint" title={p.cmd}>
            {p.cmd}
          </p>
          {windows && pending.signal === "term" && (
            <p className="text-xs">Asks the process to close. Programs without a window the service can reach (most desktop apps and console programs) refuse; use End process then.</p>
          )}
          {windows && pending.signal === "kill" && <p className="text-xs">Ends the process at once. Unsaved work in it is lost.</p>}
          {!windows && pending.signal === "kill" && <p className="text-xs">SIGKILL cannot be caught: the process ends at once without cleaning up.</p>}
          <Switch checked={tree} onChange={setTree} label="Include child processes" />
        </div>
      }
    />
  );
}

/** Nice value (Linux) or priority class (Windows). */
export function PriorityDialog({ proc, windows, classes, onClose, onDone, serverId }: { proc: Proc; windows: boolean; classes: string[]; onClose: () => void; onDone: () => void; serverId: string }) {
  const toast = useToast();
  const [nice, setNice] = useState(String(proc.nice ?? 0));
  const [cls, setCls] = useState("normal");
  const n = Number(nice);
  const valid = windows ? classes.includes(cls) : Number.isInteger(n) && n >= -20 && n <= 19 && nice.trim() !== "";
  const m = useSetProcessPriority(serverId, {
    onSuccess: () => {
      toast(windows ? `${proc.name}: priority ${CLASS_LABEL[cls] ?? cls}` : `${proc.name}: nice ${n}`);
      onDone();
    },
    onError: (e) => toast(errorText(e), "error"),
  });
  return (
    <Modal open onOpenChange={(o) => !o && onClose()} title={windows ? "Priority class" : "Renice"}>
      <div className="space-y-3">
        <p className="text-muted">
          <span className="font-mono text-fg">{proc.name}</span> (PID {proc.pid})
        </p>
        {windows ? (
          <Field label="Priority class" hint="Realtime is not offered: it can starve Windows itself.">
            <Select aria-label="Priority class" value={cls} onChange={(e) => setCls(e.target.value)}>
              {classes.map((c) => (
                <option key={c} value={c}>
                  {CLASS_LABEL[c] ?? c}
                </option>
              ))}
            </Select>
          </Field>
        ) : (
          <Field label="Nice value" hint="-20 runs first, 19 runs last. Current value preselected.">
            <Input type="number" min={-20} max={19} step={1} value={nice} onChange={(e) => setNice(e.target.value)} aria-label="Nice value" />
          </Field>
        )}
        <div className="flex justify-end gap-2">
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" disabled={!valid || m.isPending} onClick={() => m.mutate({ pid: proc.pid, body: windows ? { start_time: proc.started, class: cls } : { start_time: proc.started, nice: n } })}>
            Apply
          </Button>
        </div>
      </div>
    </Modal>
  );
}
