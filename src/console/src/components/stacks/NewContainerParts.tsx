// Pieces of the New container page: form sections, editable row lists, the
// summary lines and the view after creating.
import { Link } from "@tanstack/react-router";
import { Plus, X } from "lucide-react";
import type { ReactNode } from "react";

import { jobServer, useStack } from "../../api/stacks";
import type { Job } from "../../api/types";
import { NodeJobTabs } from "../JobLog";
import { YamlEditor } from "./parts";
import { Button, CopyButton, ErrorNote, PageCrumb, PageHeader, Skeleton, useRowKeys } from "../ui";

/** The page crumb back to Stacks. */
export const Crumb = ({ current }: { current: string }) => <PageCrumb back={<Link to="/stacks">Stacks</Link>} current={current} />;

/** A titled section of the form: bordered card with a header strip and optional note. */
export function Section({ title, note, children }: { title: string; note?: ReactNode; children: ReactNode }) {
  return (
    <section className="overflow-hidden rounded-lg border border-line bg-panel shadow-sm">
      <div className="flex min-w-0 flex-wrap items-baseline gap-x-2 border-b border-line bg-panel-2 px-4 py-2">
        <h2 className="text-[13px] font-semibold">{title}</h2>
        {note && <span className="min-w-0 text-[11px] text-faint">{note}</span>}
      </div>
      <div className="space-y-3 p-4">{children}</div>
    </section>
  );
}

/** A labelled list of rows with add/remove buttons; the hint sits with the label, and an empty list says what that means. */
export function Rows<T>({ label, hint, empty, rows, onChange, blank, render }: { label: string; hint?: ReactNode; empty: string; rows: T[]; onChange: (r: T[]) => void; blank: T; render: (r: T, set: (p: Partial<T>) => void, i: number) => ReactNode }) {
  const rowKeys = useRowKeys(rows.length);
  return (
    <div className="space-y-1">
      <div className="flex min-w-0 items-start justify-between gap-2">
        <div className="min-w-0">
          <span className="text-xs font-medium text-muted">{label}</span>
          {hint && <p className="text-[11px] text-faint">{hint}</p>}
        </div>
        <button type="button" onClick={() => onChange([...rows, { ...blank }])} className="inline-flex shrink-0 items-center gap-1 rounded border border-line px-1.5 py-0.5 text-xs text-muted hover:bg-panel-2 hover:text-accent">
          <Plus className="size-3.5" /> Add {label.toLowerCase().replace(/s$/, "")}
        </button>
      </div>
      {rows.length === 0 && <p className="rounded-md border border-dashed border-line px-2.5 py-1.5 text-xs text-faint">{empty}</p>}
      {rows.map((r, i) => (
        <div key={rowKeys.keys[i]} className="flex min-w-0 flex-wrap items-center gap-1.5 sm:flex-nowrap">
          {render(r, (p) => onChange(rows.map((x, j) => (j === i ? { ...x, ...p } : x))), i)}
          <button type="button" aria-label={`Remove ${label.toLowerCase()} row ${i + 1}`} onClick={() => {
              rowKeys.removed(i);
              onChange(rows.filter((_, j) => j !== i));
            }} className="grid size-7 shrink-0 place-items-center rounded text-faint hover:bg-panel-2 hover:text-bad">
            <X className="size-3.5" />
          </button>
        </div>
      ))}
    </div>
  );
}

/** One line of the summary column. */
export function Line({ k, children }: { k: string; children: ReactNode }) {
  return (
    <div className="flex min-w-0 gap-2">
      <dt className="w-16 shrink-0 text-faint">{k}</dt>
      <dd className="min-w-0 flex-1 truncate">{children}</dd>
    </div>
  );
}

/** Compact inputs in row lists. */
export const small = "py-1 text-xs";


/** After creating: the generated compose file and the deployment jobs. */
export function Created({ result, hostOf }: { result: { id: string; name: string; jobs: Job[] }; hostOf: (id: string) => string }) {
  const stack = useStack(result.id);
  const content = stack.data?.content ?? "";
  return (
    <>
      <Crumb current={result.name} />
      <PageHeader
        title={`Container ${result.name}`}
        description="Forge saved it as a compose stack. This is the file it generated."
        actions={
          <Link to="/stacks/$stackId" params={{ stackId: result.id }}>
            <Button variant="primary">Open stack</Button>
          </Link>
        }
      />
      <div className="max-w-5xl space-y-4">
        <div>
          <div className="mb-1 flex items-center justify-between">
            <span className="font-mono text-xs text-muted">compose.yaml · revision {stack.data?.stack.revision ?? "—"}</span>
            {content && <CopyButton text={content} />}
          </div>
          {stack.isLoading ? (
            <Skeleton rows={4} />
          ) : stack.error ? (
            <ErrorNote error={stack.error} />
          ) : (
            <YamlEditor value={content} docKey={`gen-${result.id}-${content.length}`} onChange={() => {}} readOnly height="h-56" />
          )}
        </div>
        {result.jobs.length > 0 ? (
          <NodeJobTabs jobs={result.jobs.map((j) => ({ nodeId: jobServer(j) || j.id, nodeName: hostOf(jobServer(j)), jobId: j.id }))} />
        ) : (
          <p className="text-xs text-muted">Not started. Deploy it from the stack page.</p>
        )}
      </div>
    </>
  );
}
