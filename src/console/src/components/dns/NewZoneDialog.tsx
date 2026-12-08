// Create a DNS zone.
import { Plus, X } from "lucide-react";
import { useEffect, useState } from "react";

import { Button, Field, Input, Modal } from "../ui";
import { dot } from "./model";

export function NewZoneDialog({ open, onOpenChange, onCreate }: { open: boolean; onOpenChange(o: boolean): void; onCreate(zone: string, ns: string[]): Promise<boolean> }) {
  const [name, setName] = useState("");
  const [ns, setNs] = useState<string[]>([""]);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    if (open) {
      setName("");
      setNs([""]);
    }
  }, [open]);
  const zone = dot(name.trim().toLowerCase());
  const filled = ns.map((x) => x.trim()).filter(Boolean);
  const nameservers = filled.length ? filled.map(dot) : [`ns1.${zone}`];
  const host = /^[A-Za-z0-9-]+(\.[A-Za-z0-9-]+)+\.?$/;
  return (
    <Modal open={open} onOpenChange={onOpenChange} title="New zone" description="Creates an authoritative zone with an SOA and NS records.">
      <form
        className="space-y-4"
        onSubmit={async (e) => {
          e.preventDefault();
          setBusy(true);
          const ok = await onCreate(zone, nameservers);
          setBusy(false);
          if (ok) onOpenChange(false);
        }}
      >
        <Field label="Domain">
          <Input value={name} onChange={(e) => setName(e.target.value)} placeholder="example.com" required autoFocus pattern="[A-Za-z0-9.\-]+" />
        </Field>
        <Field label="Name servers" hint={`One per row; at least two are recommended. Empty uses ns1.${name.trim() || "example.com"}.`}>
          <div className="space-y-1.5">
            {ns.map((v, i) => (
              <div key={i} className="flex items-center gap-1.5">
                <span className="w-5 text-right text-xs text-faint tabular-nums">{i + 1}</span>
                <Input
                  className={`flex-1 font-mono ${v.trim() && !host.test(v.trim()) ? "border-bad" : ""}`}
                  value={v}
                  onChange={(e) => setNs(ns.map((x, n) => (n === i ? e.target.value : x)))}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" && v.trim()) {
                      e.preventDefault();
                      setNs([...ns, ""]);
                    }
                  }}
                  placeholder={`ns${i + 1}.${name.trim() || "example.com"}`}
                  aria-label={`Name server ${i + 1}`}
                />
                <button type="button" aria-label="Remove name server" title={ns.length === 1 ? "A zone needs at least one name server" : "Remove name server"} disabled={ns.length === 1} className="rounded p-1 text-faint hover:text-bad disabled:opacity-30" onClick={() => setNs(ns.filter((_, n) => n !== i))}>
                  <X className="size-4" />
                </button>
              </div>
            ))}
            <button type="button" className="inline-flex items-center gap-1 pl-6 text-xs text-accent hover:underline" onClick={() => setNs([...ns, ""])}>
              <Plus className="size-3.5" /> Add name server
            </button>
          </div>
        </Field>
        <div className="flex justify-end gap-2">
          <Button type="button" variant="ghost" onClick={() => onOpenChange(false)}>
            Cancel
          </Button>
          <Button type="submit" variant="primary" disabled={busy || !name.trim() || filled.some((x) => !host.test(x))}>
            {busy ? "Creating…" : "Create zone"}
          </Button>
        </div>
      </form>
    </Modal>
  );
}
