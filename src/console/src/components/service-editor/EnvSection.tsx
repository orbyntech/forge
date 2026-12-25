import { ClipboardPaste, Eye, EyeOff, FileCode2, KeyRound, LayoutGrid, Lock, Plus, Trash2 } from "lucide-react";
import { useEffect, useState } from "react";

import { revealServiceEnv } from "../../api/hooks";
import { errorText, useToast } from "../../app/toast";

import type { CatalogPackage, ServiceInput } from "../../api/types";
import { Badge, Button, IconButton, Input, Modal, Mono } from "../ui";
import { KEY_RE, SEALED, looksSecret, parseDotenv } from "./sections";
import { CodeField } from "../CodeField";

type EnvRow = ServiceInput["env"][number];

/** Grid or bulk-text view toggle; lives in the card header. */
export function EnvModeToggle({ mode, onChange }: { mode: "grid" | "text"; onChange: (m: "grid" | "text") => void }) {
  return (
    <div className="flex rounded-md border border-line p-0.5 text-xs" role="tablist" aria-label="Variables view">
      {(
        [
          ["grid", LayoutGrid, "Grid"],
          ["text", FileCode2, "Bulk edit"],
        ] as const
      ).map(([id, Icon, label]) => (
        <button key={id} type="button" role="tab" aria-selected={mode === id} onClick={() => onChange(id)} className={`inline-flex items-center gap-1 rounded px-2 py-0.5 ${mode === id ? "bg-accent-soft text-accent" : "text-muted hover:text-fg"}`}>
          <Icon className="size-3.5" /> {label}
        </button>
      ))}
    </div>
  );
}

const toText = (rows: EnvRow[]) => rows.map((e) => `${e.key}=${e.secret && e.value === null ? SEALED : (e.value ?? "")}`).join("\n");

/** Rows from text, keeping stored secrets written as `<sealed>`. */
function fromText(t: string, old: EnvRow[]): EnvRow[] {
  return parseDotenv(t).map(({ key, value }) => {
    const prev = old.find((e) => e.key === key);
    return value === SEALED && prev?.secret ? { key, value: null, secret: true } : { key, value, secret: prev?.secret ?? looksSecret(key) };
  });
}

/**
 * Environment variables as a dense editable table (or `.env` text), plus the
 * installed packages whose variables the service also loads.
 */
/** How long a revealed stored secret stays on screen. */
const REVEAL_MS = 30_000;

export function EnvSection({ value, set, mode, onMode, packages, serviceId }: { value: ServiceInput; set: (p: Partial<ServiceInput>) => void; mode: "grid" | "text"; onMode: (m: "grid" | "text") => void; packages: CatalogPackage[]; serviceId?: string }) {
  const rows = value.env;
  // Only while the text is edited: otherwise it shows the form, also after Discard.
  const [draft, setText] = useState<string>();
  const saved = toText(rows);
  const text = draft ?? saved;
  const [shown, setShown] = useState<Set<number>>(new Set());
  const [paste, setPaste] = useState<string | null>(null);
  const setRows = (env: EnvRow[]) => set({ env });
  const setRow = (i: number, p: Partial<EnvRow>) => setRows(rows.map((e, j) => (j === i ? { ...e, ...p } : e)));
  const dupes = new Set(rows.map((e) => e.key).filter((k, i, a) => k && a.indexOf(k) !== i));
  const merge = (t: string) => {
    const env = [...rows];
    for (const { key, value: v } of parseDotenv(t)) {
      const at = env.findIndex((e) => e.key === key);
      // An existing row keeps its choice; the name only guesses for a new one.
      const row = { key, value: v, secret: at >= 0 ? !!env[at]?.secret : looksSecret(key) };
      if (at >= 0) env[at] = row;
      else env.push(row);
    }
    setRows(env);
  };
  // Leaving the text unedited must not rewrite the variables.
  const applyText = () => {
    if (text !== saved) setRows(fromText(text, rows));
    setText(undefined);
  };
  const switchTo = (m: "grid" | "text") => {
    if (m === mode) return;
    applyText();
    onMode(m);
  };
  const toast = useToast();
  // Stored secrets fetched on request (by variable name), hidden again after REVEAL_MS.
  const [revealed, setRevealed] = useState<Record<string, string>>({});
  useEffect(() => {
    if (!Object.keys(revealed).length) return;
    const t = window.setTimeout(() => setRevealed({}), REVEAL_MS);
    return () => window.clearTimeout(t);
  }, [revealed]);
  const reveal = async (key: string) => {
    if (!serviceId) return;
    try {
      const v = await revealServiceEnv(serviceId, key);
      setRevealed((r) => ({ ...r, [key]: v }));
    } catch (e) {
      toast(errorText(e), "error");
    }
  };
  const toggleShown = (i: number) =>
    setShown((s) => {
      const n = new Set(s);
      if (n.has(i)) n.delete(i);
      else n.add(i);
      return n;
    });
  const pkgs = packages.filter((p) => p.category === "databases" || p.category === "storage");

  return (
    <div className="space-y-3">
      <div className="flex flex-wrap items-center gap-2">
        <EnvModeToggle mode={mode} onChange={switchTo} />
        {mode === "grid" && (
          <>
            <Button type="button" variant="ghost" onClick={() => setPaste("")}>
              <ClipboardPaste className="size-4" /> Paste .env
            </Button>
            <Button type="button" onClick={() => setRows([...rows, { key: "", value: "", secret: false }])}>
              <Plus className="size-4" /> Variable
            </Button>
          </>
        )}
        <span className="ml-auto text-xs text-faint">
          {rows.length ? `${rows.length} variable${rows.length === 1 ? "" : "s"}${rows.some((e) => e.secret) ? ` · ${rows.filter((e) => e.secret).length} secret` : ""}` : "—"}
        </span>
      </div>
      {mode === "text" ? (
        <>
          <CodeField
            aria-label="Variables as .env text"
            lang="env"
            minLines={8}
            value={text}
            onChange={setText}
            onBlur={applyText}
            placeholder={"DATABASE_URL=postgres://…\nDEBUG=false"}
          />
          <p className="text-xs text-faint">
            One <Mono>KEY=value</Mono> per line. <Mono>{SEALED}</Mono> keeps a stored secret. New names that look secret are sealed.
          </p>
        </>
      ) : rows.length === 0 ? (
        <p className="rounded-md border border-dashed border-line px-3 py-2 text-xs text-faint">No variables yet. Add one, or paste a .env file.</p>
      ) : (
        <div className="overflow-x-auto rounded-md border border-line">
          <table className="w-full min-w-[520px] text-sm-dense">
            <thead className="bg-panel-2 text-left text-2xs tracking-wide text-faint uppercase">
              <tr>
                <th className="w-[36%] px-2 py-1 font-medium">Name</th>
                <th className="px-2 py-1 font-medium">Value</th>
                <th className="w-[104px] px-2 py-1 text-right font-medium">Secret</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-line">
              {rows.map((e, i) => {
                const bad = (!!e.key && !KEY_RE.test(e.key)) || dupes.has(e.key);
                const stored = e.secret && e.value === null;
                return (
                  // Index keys: a row's name is what the user is editing, so it cannot be the key.
                  <tr key={i}>
                    <td className="px-2 py-1">
                      <Input
                        aria-label={`Name of variable ${i + 1}`}
                        aria-invalid={bad || undefined}
                        className={`h-7 py-0 font-mono text-xs ${bad ? "border-bad" : ""}`}
                        value={e.key}
                        placeholder="NAME"
                        spellCheck={false}
                        onChange={(ev) => setRow(i, { key: ev.target.value.toUpperCase().replace(/[^A-Z0-9_]/g, "_"), secret: e.value ? e.secret : e.secret || looksSecret(ev.target.value) })}
                      />
                    </td>
                    <td className="px-2 py-1">
                      <Input
                        aria-label={`Value of ${e.key || `variable ${i + 1}`}`}
                        className="h-7 py-0 font-mono text-xs"
                        type={e.secret && !shown.has(i) && !(stored && e.key in revealed) ? "password" : "text"}
                        autoComplete="off"
                        value={e.value ?? (stored ? (revealed[e.key] ?? "") : "")}
                        placeholder={stored ? "•••••• stored; type to replace" : "value"}
                        spellCheck={false}
                        onChange={(ev) => setRow(i, { value: ev.target.value })}
                      />
                    </td>
                    <td className="px-1 py-1">
                      <div className="flex justify-end">
                        {e.secret && stored && serviceId ? (
                          <IconButton
                            type="button"
                            className="size-7"
                            label={e.key in revealed ? "Hide stored value" : "Reveal stored value (MFA, audited)"}
                            onClick={() => (e.key in revealed ? setRevealed((r) => Object.fromEntries(Object.entries(r).filter(([k]) => k !== e.key))) : void reveal(e.key))}
                          >
                            {e.key in revealed ? <EyeOff className="size-3.5" /> : <Eye className="size-3.5" />}
                          </IconButton>
                        ) : (
                          e.secret && (
                            <IconButton type="button" className="size-7" label={shown.has(i) ? "Hide value" : "Show value"} onClick={() => toggleShown(i)}>
                              {shown.has(i) ? <EyeOff className="size-3.5" /> : <Eye className="size-3.5" />}
                            </IconButton>
                          )
                        )}
                        <IconButton type="button" label={e.secret ? "Secret (sealed); click to make plain" : "Mark as secret"} className={`size-7 ${e.secret ? "text-warn" : ""}`} onClick={() => setRow(i, { secret: !e.secret })}>
                          {e.secret ? <Lock className="size-3.5" /> : <KeyRound className="size-3.5" />}
                        </IconButton>
                        <IconButton type="button" label={`Remove ${e.key || `variable ${i + 1}`}`} className="size-7 hover:text-bad" onClick={() => setRows(rows.filter((_, j) => j !== i))}>
                          <Trash2 className="size-3.5" />
                        </IconButton>
                      </div>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      )}
      <label className="flex items-start gap-2 border-t border-line pt-3 text-xs">
        <input type="checkbox" className="mt-0.5" checked={value.inject_log_key === true} onChange={(e) => set({ inject_log_key: e.target.checked })} />
        <span>
          <span className="font-medium">Inject a log key</span>
          <span className="block text-faint">
            At deploy, Forge adds a managed ingest key as <Mono>FORGE_LOG_KEY</Mono> and in <Mono>OTEL_EXPORTER_OTLP_HEADERS</Mono>, so Seq and OpenTelemetry clients send logs with no setup. Revoke the managed key to rotate it; the next deploy brings a new one.
          </span>
        </span>
      </label>
      <label className="flex items-start gap-2 border-t border-line pt-3 text-xs">
        <input type="checkbox" className="mt-0.5" checked={value.collect_logs === true} onChange={(e) => set({ collect_logs: e.target.checked })} />
        <span>
          <span className="font-medium">Collect output in Forge</span>
          <span className="block text-faint">
            Nodes send the service's console output (container output or systemd journal) and its log files to the <span className="font-medium">Logs</span> page. Off, only logs the service sends itself reach Forge. The service's own output is kept either way.
          </span>
        </span>
      </label>
      <div className="border-t border-line pt-3">
        <p className="mb-1.5 text-xs font-medium text-muted">Package variables</p>
        <p className="mb-2 text-xs text-faint">
          Also load an installed package's <Mono>/etc/forge/pkgs/&lt;package&gt;.env</Mono> (for example <Mono>FORGE_PKG_POSTGRESQL_URL</Mono>), before your own variables.
        </p>
        {pkgs.length === 0 ? (
          <span className="text-xs text-faint">—</span>
        ) : (
          <div className="flex flex-wrap gap-1.5">
            {pkgs.map((p) => {
              const on = value.env_files.includes(p.id);
              return (
                <button
                  key={p.id}
                  type="button"
                  aria-pressed={on}
                  onClick={() => set({ env_files: on ? value.env_files.filter((x) => x !== p.id) : [...value.env_files, p.id] })}
                  className={`rounded-full border px-2.5 py-0.5 text-xs ${on ? "border-accent bg-accent-soft text-accent" : "border-line text-muted hover:text-fg"}`}
                >
                  {p.name}
                </button>
              );
            })}
          </div>
        )}
      </div>
      {paste !== null && (
        <Modal open onOpenChange={(o) => !o && setPaste(null)} title="Paste .env" description="KEY=value lines; comments and export prefixes are fine. Existing names are updated.">
          <CodeField aria-label=".env text" lang="env" minLines={10} value={paste} onChange={setPaste} placeholder={"DATABASE_URL=postgres://…\nDEBUG=false"} />
          <div className="mt-3 flex items-center justify-between">
            <Badge>{parseDotenv(paste).length} variables</Badge>
            <Button
              type="button"
              variant="primary"
              onClick={() => {
                merge(paste);
                setPaste(null);
              }}
            >
              Import
            </Button>
          </div>
        </Modal>
      )}
    </div>
  );
}
