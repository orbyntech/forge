// Building blocks of the dense, expandable event feeds (Logs, Audit log):
// the key/value detail grid.

import type { ReactNode } from "react";

import { CopyIcon } from "../ui";

/** The vertical key/value grid of an expanded row; put `Meta` items inside. */
export function MetaGrid({ children, className = "" }: { children: ReactNode; className?: string }) {
  return <dl className={`grid max-w-3xl grid-cols-[7.5rem_minmax(0,1fr)] gap-x-3 gap-y-1 text-xs ${className}`}>{children}</dl>;
}

/**
 * One key/value pair per line: the label column, then the value (selectable,
 * optional copy button). `wrap` shows long values in full (commands, paths)
 * instead of truncating them.
 */
export function Meta({ label, value, children, mono, copy, wrap }: { label: string; value?: string; children?: ReactNode; mono?: boolean; copy?: string | null; wrap?: boolean }) {
  return (
    <div className="contents">
      <dt className="truncate text-faint" title={label}>
        {label}
      </dt>
      <dd className={`flex min-w-0 gap-1.5 ${wrap ? "items-start" : "items-center"}`}>
        <span className={`min-w-0 select-text ${wrap ? "whitespace-pre-wrap [overflow-wrap:anywhere]" : "truncate"} ${mono ? "font-mono text-2xs" : ""}`} title={wrap ? undefined : value}>
          {children ?? value}
        </span>
        {copy && <CopyIcon text={copy} label={`Copy ${label.toLowerCase()}`} className="-my-1" />}
      </dd>
    </div>
  );
}
