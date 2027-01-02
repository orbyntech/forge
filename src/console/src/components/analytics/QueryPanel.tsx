import { Loader2, Play, Save, Trash2, X } from "lucide-react";
import { useState } from "react";

import { type AnalyticsStorage, type SavedQuery, useDeleteQuery, useRunSql, useSavedQueries, useSaveQuery } from "../../api/analyticsQueries";
import { errorText, useToast } from "../../app/toast";
import { CodeField } from "../CodeField";
import { Button, Confirm, Field, IconButton, Input, Modal, Select } from "../ui";
import { Card } from "../ui/forge";
import { examplesFor } from "./examples";
import { SqlResult } from "./SqlResult";

/** What the editor holds. */
export interface Draft {
  sql: string;
  /** The text as it was opened, to tell edits. */
  base: string;
  /** The saved query it came from. */
  saved?: { id: string; name: string };
}

export const isEdited = (d: Draft) => d.sql !== d.base && d.sql.trim() !== "";

/** Minute rows were added up into the hourly history before they are deleted. */
const MINUTES = /minute|_1m$/;

type Dialogs = { kind: "save" } | { kind: "remove"; query: SavedQuery } | { kind: "rows"; sql: string; table: string; rows: number };

/** The SQL editor on the analytics store, with the saved queries. */
export function QueryPanel({ draft, storage, onDraft, onOpen, onDeleted }: { draft: Draft; storage?: AnalyticsStorage; onDraft: (d: Draft) => void; onOpen: (d: Draft) => void; onDeleted: () => void }) {
  const saved = useSavedQueries();
  const run = useRunSql();
  const save = useSaveQuery();
  const remove = useDeleteQuery();
  const toast = useToast();
  const [dialog, setDialog] = useState<Dialogs | null>(null);
  const list = saved.data ?? [];
  const examples = storage ? examplesFor(storage.dialect) : [];
  const current = list.find((q) => q.id === draft.saved?.id);
  const blank = !draft.sql.trim();
  const tables = storage?.groups.flatMap((g) => g.tables) ?? [];

  const start = (sql: string) => {
    if (!sql.trim() || run.isPending) return;
    run.mutate(
      { sql },
      {
        onSuccess: ({ outcome }) => {
          if (outcome.kind === "would_delete" && outcome.rows > 0) setDialog({ kind: "rows", sql, table: outcome.table, rows: outcome.rows });
        },
      },
    );
  };

  const pick = (value: string) => {
    const query = list.find((q) => `q:${q.id}` === value);
    const example = examples.find((e) => `e:${e.name}` === value);
    if (query) onOpen({ sql: query.sql, base: query.sql, saved: { id: query.id, name: query.name } });
    else if (example) onOpen({ sql: example.sql, base: example.sql });
    else onOpen({ sql: "", base: "" });
  };

  const update = (q: SavedQuery) =>
    save.mutate(
      { id: q.id, name: q.name, sql: draft.sql },
      {
        onSuccess: () => {
          onDraft({ ...draft, base: draft.sql });
          toast(`Saved ${q.name}`);
        },
        onError: (e) => toast(errorText(e), "error"),
      },
    );

  return (
    <Card
      flush
      title="Query Analytics"
      sub="Run SELECT or DELETE on the analytics store. A DELETE shows how many rows it matches and asks before it deletes them."
      aside={
        <Select aria-label="Open a query" className="w-64" value={current ? `q:${current.id}` : ""} onChange={(e) => pick(e.target.value)}>
          <option value="">New query</option>
          {list.length > 0 && (
            <optgroup label="Saved queries">
              {list.map((q) => (
                <option key={q.id} value={`q:${q.id}`}>
                  {q.name}
                </option>
              ))}
            </optgroup>
          )}
          <optgroup label="Examples">
            {examples.map((e) => (
              <option key={e.name} value={`e:${e.name}`}>
                {e.name}
              </option>
            ))}
          </optgroup>
        </Select>
      }
    >
      {saved.isError && <p className="border-b border-line px-4 py-2 text-xs text-bad">Saved queries could not be loaded: {errorText(saved.error)}</p>}
      <div className="space-y-2 p-4">
        <CodeField lang="sql" aria-label="SQL" minLines={7} maxLines={24} value={draft.sql} placeholder="SELECT * FROM app_logs ORDER BY ts DESC LIMIT 100" onChange={(sql) => onDraft({ ...draft, sql })} onSubmit={start} />
        <div className="flex flex-wrap items-center gap-2">
          <Button variant="primary" onClick={() => start(draft.sql)} disabled={blank || run.isPending} title="Ctrl+Enter">
            {run.isPending ? <Loader2 className="size-4 animate-spin" /> : <Play className="size-4" />}
            Run
          </Button>
          {current && (
            <Button onClick={() => update(current)} disabled={!isEdited(draft) || save.isPending}>
              <Save className="size-4" /> Save
            </Button>
          )}
          <Button onClick={() => setDialog({ kind: "save" })} disabled={blank}>
            {!current && <Save className="size-4" />} Save as…
          </Button>
          {current && (
            <Button variant="ghost" onClick={() => setDialog({ kind: "remove", query: current })}>
              <Trash2 className="size-4" /> Delete query
            </Button>
          )}
          {isEdited(draft) && <span className="text-xs text-muted">{current ? `${current.name} has unsaved changes` : "Not saved"}</span>}
        </div>
        {tables.length > 0 && (
          <details className="text-xs">
            <summary className="cursor-pointer text-muted hover:text-fg">Tables and columns</summary>
            <dl className="mt-2 space-y-1.5">
              {tables.map((t) => (
                <div key={t.name}>
                  <dt className="font-mono font-semibold">{t.name}</dt>
                  <dd className="font-mono text-2xs break-words text-muted select-text">{t.columns.length ? t.columns.map((c) => `${c.name} ${c.kind}`).join(", ") : "No data yet"}</dd>
                </div>
              ))}
            </dl>
          </details>
        )}
      </div>
      {run.isError ? (
        <div role="alert" className="flex items-start gap-2 border-t border-line bg-bad-soft px-4 py-2 text-bad">
          <p className="min-w-0 grow py-1 font-mono text-xs break-words whitespace-pre-wrap select-text">{errorText(run.error)}</p>
          <IconButton label="Clear the error" onClick={() => run.reset()}>
            <X className="size-4" />
          </IconButton>
        </div>
      ) : (
        run.data && <SqlResult key={run.submittedAt} outcome={run.data.outcome} ms={run.data.ms} onClear={() => run.reset()} />
      )}

      {dialog?.kind === "save" && (
        <SaveAs
          sql={draft.sql}
          onClose={() => setDialog(null)}
          onSaved={(q) => {
            setDialog(null);
            onDraft({ sql: draft.sql, base: draft.sql, saved: { id: q.id, name: q.name } });
            toast(`Saved ${q.name}`);
          }}
        />
      )}
      {dialog?.kind === "remove" && (
        <Confirm
          open
          onOpenChange={(o) => !o && setDialog(null)}
          title={`Delete the saved query ${dialog.query.name}?`}
          body="It is removed for every administrator. The stored data is not affected, and the text stays in your editor."
          confirmLabel="Delete query"
          busy={remove.isPending}
          onConfirm={() =>
            remove.mutate(dialog.query.id, {
              onSuccess: () => {
                setDialog(null);
                onDraft({ sql: draft.sql, base: "" });
              },
              onError: (e) => toast(errorText(e), "error"),
            })
          }
        />
      )}
      {dialog?.kind === "rows" && (
        <Confirm
          open
          onOpenChange={(o) => !o && setDialog(null)}
          title={`Delete ${dialog.rows.toLocaleString()} ${dialog.rows === 1 ? "row" : "rows"} from ${dialog.table}?`}
          body={
            <>
              <p>This cannot be undone.{MINUTES.test(dialog.table) && " The hourly history keeps what these minutes added up to."}</p>
              <pre className="mt-3 max-h-48 overflow-auto rounded-md border border-line bg-panel-2 p-2 font-mono text-xs whitespace-pre-wrap text-fg">{dialog.sql}</pre>
            </>
          }
          confirmLabel="Delete rows"
          busy={run.isPending}
          onConfirm={() =>
            run.mutate(
              { sql: dialog.sql, confirm: true },
              {
                onSettled: () => {
                  setDialog(null);
                  onDeleted();
                },
              },
            )
          }
        />
      )}
    </Card>
  );
}

function SaveAs({ sql, onClose, onSaved }: { sql: string; onClose: () => void; onSaved: (q: SavedQuery) => void }) {
  const save = useSaveQuery();
  const [name, setName] = useState("");
  return (
    <Modal open onOpenChange={(o) => !o && onClose()} title="Save the query" description="Every administrator sees the saved queries and can change them.">
      <form
        className="space-y-3"
        onSubmit={(e) => {
          e.preventDefault();
          if (name.trim()) save.mutate({ name: name.trim(), sql }, { onSuccess: onSaved });
        }}
      >
        <Field label="Name" hint="Up to 80 characters, unique.">
          <Input autoFocus value={name} maxLength={80} onChange={(e) => setName(e.target.value)} placeholder="Old debug lines" />
        </Field>
        {save.isError && <p className="text-xs text-bad">{errorText(save.error)}</p>}
        <div className="flex justify-end gap-2">
          <Button type="button" variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button type="submit" variant="primary" disabled={!name.trim() || save.isPending}>
            Save
          </Button>
        </div>
      </form>
    </Modal>
  );
}
