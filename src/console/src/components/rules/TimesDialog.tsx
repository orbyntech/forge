// How long requests wait, and approvals can be used (D-336).
import { Loader2 } from "lucide-react";

import { type ApprovalTimes, useSetApprovalTimes } from "../../api/remoteRules";
import { errorText, useToast } from "../../app/toast";
import { sentence } from "../../lib/format";
import { useForm } from "../../lib/useForm";
import { Button, Field, Input, Modal } from "../ui";
import { timesOf } from "./rules";

export function TimesDialog({ times, onClose }: { times: ApprovalTimes; onClose: () => void }) {
  const [form, set] = useForm({ answer: String(times.answer_minutes), use: String(times.use_minutes) });
  const save = useSetApprovalTimes();
  const toast = useToast();
  const next = timesOf(form.answer, form.use);
  const problem = typeof next === "string" ? next : null;

  return (
    <Modal open onOpenChange={(o) => !o && !save.isPending && onClose()} title="Times of approvals" description="For every command rule. Requests that wait already keep their time.">
      <form
        className="space-y-3"
        onSubmit={(e) => {
          e.preventDefault();
          if (typeof next === "string") return;
          save.mutate(next, {
            onSuccess: () => {
              toast("Times saved");
              onClose();
            },
          });
        }}
      >
        <Field label="Minutes to answer" hint="A request nobody answered ends after this long; 1 to 1440.">
          <Input autoFocus inputMode="numeric" className="block w-24 tabular-nums" value={form.answer} onChange={(e) => set({ answer: e.target.value })} />
        </Field>
        <Field label="Minutes to use it" hint="An approval that is not used within this time is lost; 1 to 240.">
          <Input inputMode="numeric" className="block w-24 tabular-nums" value={form.use} onChange={(e) => set({ use: e.target.value })} />
        </Field>
        {save.isError && (
          <p role="alert" className="text-xs text-bad">
            {sentence(errorText(save.error))}
          </p>
        )}
        <div className="flex items-center justify-end gap-2">
          <span className="mr-auto text-xs text-muted">{problem}</span>
          <Button variant="ghost" onClick={onClose} disabled={save.isPending}>
            Cancel
          </Button>
          <Button type="submit" variant="primary" disabled={!!problem || save.isPending}>
            {save.isPending && <Loader2 className="size-4 animate-spin" />}
            Save
          </Button>
        </div>
      </form>
    </Modal>
  );
}
