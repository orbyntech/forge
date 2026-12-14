import { Eye, EyeOff, KeyRound, Loader2, Plus, Trash2 } from "lucide-react";
import { useEffect, useState } from "react";

import { analyticsUnavailable } from "../../api/analytics";
import { type CreatedLogKey, type LogKey, revealLogIngestKey, useCreateLogIngestKey, useLogIngestKeys, useLogStoreUnavailable, useRevokeLogIngestKey } from "../../api/logs";
import { errorText, useToast } from "../../app/toast";
import { Button, Confirm, CopyButton, CopyIcon, Empty, ErrorNote, Field, Input, Modal, Panel, Skeleton, ago, time } from "../ui";

/** How long a revealed key stays on screen (and in memory). */
const REVEAL_SECONDS = 30;

/** Keys a service uses to send Seq/CLEF events to Forge. */
export function LogIngestKeys({ appId, appName, inset = false }: { appId: string; appName: string; inset?: boolean }) {
  const keys = useLogIngestKeys(appId);
  const revoke = useRevokeLogIngestKey(appId);
  const toast = useToast();
  const [creating, setCreating] = useState(false);
  const [revoking, setRevoking] = useState<LogKey | null>(null);
  const off = analyticsUnavailable(keys.error);
  // Keys list without analytics; the store says whether events can land.
  const storeOff = useLogStoreUnavailable(appId);
  const list = keys.data ?? [];
  // Tokens fetched on request, by key id; each drops out after REVEAL_SECONDS.
  const [revealed, setRevealed] = useState<Record<string, { token: string; until: number }>>({});
  const [revealing, setRevealing] = useState<string | null>(null);
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!Object.keys(revealed).length) return;
    const t = window.setInterval(() => {
      const at = Date.now();
      setNow(at);
      setRevealed((r) => (Object.values(r).some((v) => v.until <= at) ? Object.fromEntries(Object.entries(r).filter(([, v]) => v.until > at)) : r));
    }, 1000);
    return () => window.clearInterval(t);
  }, [revealed]);
  const hide = (id: string) => setRevealed((r) => Object.fromEntries(Object.entries(r).filter(([k]) => k !== id)));
  const reveal = async (k: LogKey) => {
    setRevealing(k.id);
    try {
      const token = await revealLogIngestKey(k.id);
      const at = Date.now();
      setNow(at);
      setRevealed((r) => ({ ...r, [k.id]: { token, until: at + REVEAL_SECONDS * 1000 } }));
    } catch (e) {
      toast(errorText(e), "error");
    } finally {
      setRevealing(null);
    }
  };

  return (
    <Panel
      inset={inset}
      description={inset ? "The service sends structured logs (Seq / CLEF) to Forge with one of these keys." : undefined}
      title={list.length ? `Log ingest keys · ${list.length}` : "Log ingest keys"}
      actions={
        <Button className="h-7 px-2 text-xs" onClick={() => setCreating(true)} disabled={!!off} title={off ? "Analytics is off" : "The service sends structured logs (Seq / CLEF) with one of these keys"}>
          <Plus className="size-3.5" /> New key
        </Button>
      }
    >
      {storeOff && !off && <p className="border-b border-line px-4 py-2 text-xs text-warn">{storeOff} Events sent with these keys are refused until analytics is available.</p>}
      {keys.isPending ? (
        <Skeleton rows={2} />
      ) : off ? (
        <p className="px-4 py-3 text-xs text-muted">{off} Log ingest needs the analytics database.</p>
      ) : keys.isError ? (
        <ErrorNote error={keys.error} />
      ) : list.length === 0 ? (
        <Empty compact={inset} icon={<KeyRound className="size-5" />} title="No ingest keys" action={inset ? undefined : <Button onClick={() => setCreating(true)}>Create a key</Button>}>
          {inset ? "Create one and point the service's logger at Forge." : "The service sends structured logs (Seq / CLEF) with a key. Create one and configure the service's logger to send events to Forge."}
        </Empty>
      ) : (
        <ul className="divide-y divide-line">
          {list.map((k) => {
            const shown = revealed[k.id];
            return (
              <li key={k.id} className="px-3 py-1 text-sm-dense">
                <div className="flex min-w-0 items-center gap-2">
                  <KeyRound className="size-3.5 shrink-0 text-faint" />
                  <span className="min-w-16 flex-1 truncate font-medium" title={k.name}>
                    {k.name}
                  </span>
                  <span className="shrink-0 font-mono text-2xs text-muted">{k.prefix}…</span>
                  {k.managed && (
                    <span className="shrink-0 rounded bg-accent-soft px-1.5 text-[10px] text-accent" title="Injected into the service's environment at deploy. Revoke it to rotate; the next deploy brings a new one.">
                      managed
                    </span>
                  )}
                  <span className="shrink-0 text-xs whitespace-nowrap text-faint" title={k.last_used_at ? time(k.last_used_at) : "Never used"}>
                    {k.last_used_at ? `used ${ago(k.last_used_at)}` : "never used"}
                  </span>
                  <span className="hidden shrink-0 text-xs whitespace-nowrap text-faint 2xl:inline" title={time(k.created_at)}>
                    created {ago(k.created_at)}
                  </span>
                  <button
                    type="button"
                    aria-label={shown ? `Hide ${k.name}` : `Reveal ${k.name}`}
                    title={shown ? "Hide the key" : "Reveal the key (admins, MFA, audited)"}
                    disabled={revealing === k.id}
                    className="grid size-7 place-items-center rounded text-muted hover:bg-panel-2 hover:text-fg focus-visible:outline-2 focus-visible:outline-accent disabled:cursor-wait"
                    onClick={() => (shown ? hide(k.id) : void reveal(k))}
                  >
                    {revealing === k.id ? <Loader2 className="size-3.5 animate-spin" /> : shown ? <EyeOff className="size-3.5" /> : <Eye className="size-3.5" />}
                  </button>
                  <button type="button" aria-label={`Revoke ${k.name}`} title="Revoke" className="grid size-7 place-items-center rounded text-muted hover:bg-bad-soft hover:text-bad" onClick={() => setRevoking(k)}>
                    <Trash2 className="size-3.5" />
                  </button>
                </div>
                {shown && (
                  <div className="mt-0.5 mb-1 flex min-w-0 items-center gap-2 pl-5">
                    <code className="min-w-0 flex-1 truncate rounded border border-line bg-panel-2 px-2 py-1 font-mono text-2xs select-all" title={shown.token}>
                      {shown.token}
                    </code>
                    <CopyButton text={shown.token} />
                    <span className="w-14 shrink-0 text-right font-mono text-2xs text-faint tabular-nums" title="Hidden again after this">
                      {Math.max(0, Math.ceil((shown.until - now) / 1000))}s
                    </span>
                  </div>
                )}
              </li>
            );
          })}
        </ul>
      )}
      {creating && <CreateKeyDialog appId={appId} appName={appName} onClose={() => setCreating(false)} />}
      {revoking && (
        <Confirm
          open
          onOpenChange={(o) => !o && setRevoking(null)}
          title={`Revoke "${revoking.name}"?`}
          body={
            <>
              Senders using the key <span className="font-mono text-xs">{revoking.prefix}…</span> are rejected from now on and their events are lost. Events already stored stay. This
              cannot be undone; give the service a new key first.
            </>
          }
          confirmLabel="Revoke key"
          busy={revoke.isPending}
          onConfirm={() =>
            revoke.mutate(revoking.id, {
              onSuccess: () => {
                toast(`Revoked ${revoking.name}`);
                setRevoking(null);
              },
              onError: (e) => toast(errorText(e), "error"),
            })
          }
        />
      )}
    </Panel>
  );
}

function CreateKeyDialog({ appId, appName, onClose }: { appId: string; appName: string; onClose: () => void }) {
  const create = useCreateLogIngestKey(appId);
  const toast = useToast();
  const [form, setForm] = useState({ name: `${appName}-logs` });
  // The response is kept by the mutation only while the dialog is mounted; closing drops the token.
  const created: CreatedLogKey | undefined = create.data;

  return (
    <Modal open onOpenChange={(o) => !o && onClose()} title={created ? "Ingest key created" : "New log ingest key"} description={created ? undefined : `For ${appName}.`} wide={!!created}>
      {created ? (
        <Created created={created} onClose={onClose} />
      ) : (
        <form
          className="space-y-4"
          onSubmit={(e) => {
            e.preventDefault();
            create.mutate(form.name.trim(), { onSuccess: () => toast("Key created"), onError: (er) => toast(errorText(er), "error") });
          }}
        >
          <Field label="Name" hint="Where the key is used, e.g. production.">
            <Input autoFocus value={form.name} onChange={(e) => setForm({ ...form, name: e.target.value })} maxLength={100} required />
          </Field>
          <div className="flex justify-end gap-2">
            <Button type="button" onClick={onClose}>
              Cancel
            </Button>
            <Button type="submit" variant="primary" disabled={create.isPending || !form.name.trim()}>
              {create.isPending && <Loader2 className="size-4 animate-spin" />}
              Create key
            </Button>
          </div>
        </form>
      )}
    </Modal>
  );
}

function Snippet({ label, text }: { label: string; text: string }) {
  return (
    <div>
      <div className="mb-1 flex items-center justify-between text-xs text-muted">
        {label}
        <CopyIcon text={text} label={`Copy ${label}`} />
      </div>
      <pre className="overflow-x-auto rounded-md border border-line bg-term p-2 font-mono text-2xs leading-relaxed text-term-fg select-text">{text}</pre>
    </div>
  );
}

function Created({ created, onClose }: { created: CreatedLogKey; onClose: () => void }) {
  const origin = window.location.origin;
  const token = created.token ?? "";
  return (
    <div className="space-y-3">
      <p className="rounded-md bg-warn-soft px-3 py-2 text-xs text-warn">Copy the key now. Later, only admins can reveal it again (with MFA; audited).</p>
      <div className="flex min-w-0 items-center gap-2">
        <code className="min-w-0 flex-1 truncate rounded-md border border-line bg-panel-2 px-2 py-1.5 font-mono text-xs select-all" title={token}>
          {token}
        </code>
        <CopyButton text={token} />
      </div>
      <Snippet label="Serilog (.NET)" text={`Log.Logger = new LoggerConfiguration()\n    .WriteTo.Seq("${origin}", apiKey: "${token}")\n    .CreateLogger();`} />
      <Snippet
        label="CLEF over HTTP"
        text={`curl -X POST "${origin}/api/events/raw?clef" \\\n  -H "X-Seq-ApiKey: ${token}" \\\n  -H "Content-Type: application/vnd.serilog.clef" \\\n  --data-binary '{"@t":"2026-01-01T12:00:00Z","@l":"Information","@mt":"Hello {User}","User":"alice"}'`}
      />
      <div className="flex justify-end">
        <Button variant="primary" onClick={onClose}>
          Done
        </Button>
      </div>
    </div>
  );
}
