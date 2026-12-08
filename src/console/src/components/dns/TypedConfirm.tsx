// Confirm a DNS deletion, optionally by typing the zone name.
import { useEffect, useState } from "react";

import { Button, Field, Input, Modal } from "../ui";

/** Confirmation; with `word`, the user has to type it first. */
export function TypedConfirm({
  open,
  onOpenChange,
  title,
  body,
  word,
  onConfirm,
}: {
  open: boolean;
  onOpenChange(o: boolean): void;
  title: string;
  body: string;
  word?: string;
  onConfirm(): Promise<boolean>;
}) {
  const [typed, setTyped] = useState("");
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    if (open) setTyped("");
  }, [open]);
  const ready = !word || typed.trim() === word;
  return (
    <Modal open={open} onOpenChange={onOpenChange} title={title}>
      <form
        className="space-y-4"
        onSubmit={async (e) => {
          e.preventDefault();
          if (!ready) return;
          setBusy(true);
          const ok = await onConfirm();
          setBusy(false);
          if (ok) onOpenChange(false);
        }}
      >
        <p className="text-[13px] break-all text-muted">{body}</p>
        {word && (
          <Field label="Type the zone name to confirm" hint={<span className="font-mono">{word}</span>}>
            <Input value={typed} onChange={(e) => setTyped(e.target.value)} autoComplete="off" spellCheck={false} autoFocus />
          </Field>
        )}
        <div className="flex justify-end gap-2">
          <Button type="button" variant="ghost" onClick={() => onOpenChange(false)}>
            Cancel
          </Button>
          <Button variant="danger" disabled={!ready || busy}>
            {busy ? "Deleting…" : "Delete"}
          </Button>
        </div>
      </form>
    </Modal>
  );
}
