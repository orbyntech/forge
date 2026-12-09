// Add or edit a DNS record.
import { Trash2 } from "lucide-react";
import { useEffect, useState } from "react";

import { Button, Field, IconButton, Input, Modal, Select } from "../ui";
import type { Rec } from "../../api/dns";
import { TYPES, EDITABLE, TTLS, toWire, fromWire, relName } from "./model";

export function RecordDialog({
  zone,
  rec,
  existing,
  onClose,
  onSave,
}: {
  zone: string;
  rec: Rec | "new" | undefined;
  existing: Rec[];
  onClose(): void;
  onSave(r: Rec, replaced?: Rec): Promise<boolean>;
}) {
  const editing = rec && rec !== "new" ? rec : undefined;
  const [name, setName] = useState("");
  const [type, setType] = useState("A");
  const [ttl, setTtl] = useState(300);
  const [values, setValues] = useState<{ value: string; priority: number }[]>([{ value: "", priority: 10 }]);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (!rec) return;
    if (editing) {
      setName(relName(editing.name, zone));
      setType(editing.type);
      setTtl(editing.ttl);
      setValues(editing.contents.map((c) => fromWire(editing.type, c)));
    } else {
      setName("");
      setType("A");
      setTtl(300);
      setValues([{ value: "", priority: 10 }]);
    }
  }, [rec, editing, zone]);

  const spec = TYPES[type] ?? TYPES.A!;
  const fqdn = name.trim() === "" || name.trim() === "@" ? zone : name.endsWith(".") ? name.trim() : `${name.trim()}.${zone}`;
  const clash = !editing || editing.name !== fqdn || editing.type !== type ? existing.find((r) => r.name === fqdn && r.type === type) : undefined;
  const cnameConflict = type === "CNAME" ? existing.some((r) => r.name === fqdn && r.type !== "CNAME") : existing.some((r) => r.name === fqdn && r.type === "CNAME");
  const filled = values.filter((v) => v.value.trim());

  return (
    <Modal open={!!rec} onOpenChange={(o) => !o && onClose()} title={editing ? "Edit record" : "Add record"} description={zone} wide>
      <form
        className="space-y-4"
        onSubmit={async (e) => {
          e.preventDefault();
          setBusy(true);
          const ok = await onSave({ name: fqdn, type, ttl, contents: filled.map((v) => toWire(type, v.value, v.priority)) }, editing);
          setBusy(false);
          if (ok) onClose();
        }}
      >
        <div className="grid gap-3 sm:grid-cols-[1fr_140px]">
          <Field label="Name" hint={<span className="font-mono">{fqdn}</span>}>
            <div className="flex items-center rounded-md border border-line focus-within:border-accent">
              <input data-bare className="min-w-0 flex-1 bg-transparent px-2.5 py-1.5 text-sm-dense outline-none" value={name} onChange={(e) => setName(e.target.value)} placeholder="@ or www" autoFocus />
              <span className="pr-2.5 font-mono text-xs text-faint">.{zone.replace(/\.$/, "")}</span>
            </div>
          </Field>
          <Field label="Type">
            <Select value={type} onChange={(e) => setType(e.target.value)}>
              {EDITABLE.map((t) => (
                <option key={t}>{t}</option>
              ))}
            </Select>
          </Field>
        </div>

        <Field label={type === "CNAME" ? "Target" : "Values"} hint={spec.hint + (type === "CNAME" ? "" : ". Several values are answered round robin.")}>
          <div className="space-y-2">
            {values.map((v, i) => (
              <div key={i} className="flex gap-2">
                {spec.priority && (
                  <Input
                    className="w-20"
                    type="number"
                    min={0}
                    title="Priority"
                    value={v.priority}
                    onChange={(e) => setValues(values.map((x, j) => (j === i ? { ...x, priority: Number(e.target.value) } : x)))}
                  />
                )}
                <Input className="flex-1 font-mono" value={v.value} placeholder={spec.placeholder} onChange={(e) => setValues(values.map((x, j) => (j === i ? { ...x, value: e.target.value } : x)))} />
                {values.length > 1 && (
                  <IconButton label="Remove value" type="button" onClick={() => setValues(values.filter((_, j) => j !== i))}>
                    <Trash2 className="size-4" />
                  </IconButton>
                )}
              </div>
            ))}
            {type !== "CNAME" && (
              <button type="button" className="text-xs text-accent hover:underline" onClick={() => setValues([...values, { value: "", priority: 10 }])}>
                + Add value
              </button>
            )}
          </div>
        </Field>

        <Field label="TTL" hint="How long resolvers may cache the answer.">
          <div className="flex flex-wrap items-center gap-1.5">
            {TTLS.map(([s, label]) => (
              <button
                type="button"
                key={s}
                onClick={() => setTtl(s)}
                className={`rounded-md border px-2.5 py-1 text-xs ${ttl === s ? "border-accent/40 bg-accent-soft text-accent" : "border-line text-muted hover:text-fg"}`}
              >
                {label}
              </button>
            ))}
            <Input className="w-24 py-1" type="number" min={30} value={ttl} onChange={(e) => setTtl(Number(e.target.value))} />
            <span className="text-xs text-faint">seconds</span>
          </div>
        </Field>

        {clash && <p className="rounded-md bg-warn-soft px-3 py-2 text-sm-dense text-warn">A {type} record for this name exists; saving replaces its {clash.contents.length} value(s).</p>}
        {cnameConflict && <p className="rounded-md bg-bad-soft px-3 py-2 text-sm-dense text-bad">A CNAME cannot share its name with other records.</p>}

        <div className="flex justify-end gap-2">
          <Button type="button" variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button type="submit" variant="primary" disabled={busy || filled.length === 0 || cnameConflict || (type === "CNAME" && filled.length > 1)}>
            {busy ? "Saving…" : editing ? "Save changes" : "Add record"}
          </Button>
        </div>
      </form>
    </Modal>
  );
}
