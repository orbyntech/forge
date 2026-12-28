// Asks for more time on a node whose access window closes, or closed within
// the last hour (D-336). Somebody with the right to approve there decides.
import { Clock, Loader2 } from "lucide-react";

import { useAskMoreTime } from "../../api/remoteRequests";
import { ApiError } from "../../api/client";
import { errorText } from "../../app/toast";
import { sentence } from "../../lib/format";
import { useForm } from "../../lib/useForm";
import { Button, Field, Input, Modal, Select } from "../ui";
import { Hint } from "../ui/forge";
import { RequestLink } from "./parts";
import { LONGEST_REASON, minutesText, moreText, oneLine, reasonProblem } from "./requests";

/** The server allows 1 to 240. */
const MINUTES = [15, 30, 60, 120, 240];

export function AskMoreTime({ node, onClose }: { node: { id: string; name: string }; onClose: () => void }) {
  const [form, set] = useForm({ minutes: 30, reason: "" });
  const ask = useAskMoreTime();
  const asked = ask.isSuccess;
  const problem = reasonProblem(form.reason, true);

  return (
    <Modal open onOpenChange={(o) => !o && !ask.isPending && onClose()} title="Ask for more time" description={`On ${node.name}, after your access window closes.`}>
      {asked ? (
        <div className="space-y-3 text-sm-dense">
          <p>
            You asked for <b>{moreText(form.minutes)}</b> on <b>{node.name}</b>. Somebody else decides; the time counts from the approval. A terminal that closed before then has to be opened again.
          </p>
          <div className="flex items-center justify-end gap-3">
            {ask.data && <RequestLink id={ask.data.id} onClick={onClose} className="mr-auto" />}
            <Button onClick={onClose}>Close</Button>
          </div>
        </div>
      ) : (
        <form
          className="space-y-3"
          onSubmit={(e) => {
            e.preventDefault();
            // The dialog may have been opened from inside another form.
            e.stopPropagation();
            if (!problem) ask.mutate({ server_id: node.id, minutes: form.minutes, reason: oneLine(form.reason) });
          }}
        >
          <Field label="How long">
            <Select aria-label="How long" value={String(form.minutes)} onChange={(e) => set({ minutes: Number(e.target.value) })}>
              {MINUTES.map((m) => (
                <option key={m} value={m}>
                  {minutesText(m)}
                </option>
              ))}
            </Select>
          </Field>
          <Field label="Reason" hint="The person who decides reads it.">
            <Input autoFocus value={form.reason} onChange={(e) => set({ reason: e.target.value })} placeholder="The migration runs late" maxLength={LONGEST_REASON} />
          </Field>
          <Hint icon={<Clock className="i" />}>You get the same access again, on this node only, and it ends by itself. You can ask while your window is open and within an hour after it closed.</Hint>
          {ask.isError && (
            <p role="alert" className="rounded-md bg-bad-soft px-3 py-2 text-sm-dense text-bad">
              {ask.error instanceof ApiError && (ask.error.status === 404 || ask.error.status === 405) ? "This server cannot extend access yet. Update Orbyn Forge." : sentence(errorText(ask.error))}
            </p>
          )}
          <div className="flex justify-end gap-2">
            <Button variant="ghost" onClick={onClose} disabled={ask.isPending}>
              Cancel
            </Button>
            <Button type="submit" variant="primary" disabled={!!problem || ask.isPending} title={problem ?? undefined}>
              {ask.isPending && <Loader2 className="size-4 animate-spin" />}
              Ask for more time
            </Button>
          </div>
        </form>
      )}
    </Modal>
  );
}
