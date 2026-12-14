import { ChevronLeft, ChevronRight, Lock } from "lucide-react";
import { type HTMLAttributes, type ReactNode } from "react";

import { errorText } from "../../lib/errors";

/**
 * Compact page header: eyebrow and title, a one-line description (full text in
 * the tooltip), and actions (incl. a `ViewToggle`) on the title row.
 */
export function PageHeader({ title, description, actions, eyebrow }: { title: ReactNode; description?: string; actions?: ReactNode; eyebrow?: ReactNode }) {
  return (
    <div className="mb-3 flex flex-wrap items-center justify-between gap-x-4 gap-y-2">
      <div className="min-w-0 flex-1 basis-64">
        {eyebrow && <div className="truncate text-[10px] leading-4 font-semibold tracking-wider text-faint uppercase">{eyebrow}</div>}
        <h1 className="truncate text-lg leading-6 font-semibold tracking-tight">{title}</h1>
        {description && (
          <p className="truncate text-xs text-muted" title={description}>
            {description}
          </p>
        )}
      </div>
      {actions && <div className="flex flex-wrap items-center gap-2">{actions}</div>}
    </div>
  );
}

/**
 * One-line toolbar at the top of a tab panel: a short note on the left (full
 * text in the tooltip), actions on the right. Use it instead of a second page header.
 */
export function SectionBar({ description, actions }: { description?: string; actions?: ReactNode }) {
  return (
    <div className="mb-3 flex min-w-0 flex-wrap items-center justify-between gap-2">
      <p className="min-w-0 flex-1 basis-64 truncate text-xs text-muted" title={description}>
        {description}
      </p>
      {actions && <div className="flex flex-wrap items-center gap-2">{actions}</div>}
    </div>
  );
}

/**
 * Back link above a full-page form: "‹ Stacks › New stack". Pass the parent
 * as a router `<Link>` in `back` (typed routes stay checked at the call site).
 */
export function PageCrumb({ back, current }: { back: ReactNode; current: string }) {
  return (
    <nav aria-label="Breadcrumb" className="mb-2 flex min-w-0 items-center gap-1 text-xs text-muted">
      <span className="inline-flex shrink-0 items-center gap-0.5 [&_a]:rounded [&_a:hover]:text-fg">
        <ChevronLeft className="size-3.5" aria-hidden />
        {back}
      </span>
      <ChevronRight className="size-3 shrink-0 text-faint" aria-hidden />
      <span className="truncate text-fg" title={current}>
        {current}
      </span>
    </nav>
  );
}

/**
 * Sticky action bar at the bottom of a full-page form: a note on the left, buttons on the right.
 * `-bottom-5` cancels `<main>`'s bottom padding (`py-5`), which sticky positioning keeps clear,
 * so the bar sits flush with the bottom edge with no content showing below it.
 */
export function ActionBar({ note, children }: { note?: ReactNode; children: ReactNode }) {
  return (
    <div className="sticky -bottom-5 z-10 -mx-4 mt-4 -mb-5 flex flex-wrap items-center justify-end gap-2 border-t border-line bg-bg/95 px-4 py-2.5 backdrop-blur md:-mx-6 md:px-6">
      {note && <span className="mr-auto min-w-0 text-2xs text-faint">{note}</span>}
      {children}
    </div>
  );
}

export function Panel({
  title,
  description,
  actions,
  children,
  className = "",
  inset = false,
}: {
  title?: string;
  description?: ReactNode;
  actions?: ReactNode;
  children: ReactNode;
  className?: string;
  /** Inside a card that already has a header: drop the title and the card chrome, keep a one-line toolbar and a bordered box. */
  inset?: boolean;
}) {
  if (inset) {
    return (
      <section className={`space-y-2 ${className}`}>
        {(description || actions) && (
          <div className="flex flex-wrap items-center gap-2">
            <p className="min-w-0 flex-1 text-xs text-muted">{description}</p>
            {actions}
          </div>
        )}
        <div className="overflow-hidden rounded-md border border-line bg-panel">{children}</div>
      </section>
    );
  }

  return (
    <section className={`rounded-lg border border-line bg-panel shadow-[var(--shadow-card)] ${className}`}>
      {(title || actions) && (
        <header className="card-head flex flex-wrap items-center justify-between gap-2 rounded-t-lg border-b border-line px-4 py-2.5">
          <div>
            {title && <h2 className="font-semibold">{title}</h2>}
            {description && <p className="text-xs text-muted">{description}</p>}
          </div>
          {actions}
        </header>
      )}
      {children}
    </section>
  );
}

export function Stat({ label, value, hint, icon, tone: t, onClick }: { label: string; value: ReactNode; hint?: string; icon?: ReactNode; tone?: "ok" | "warn" | "bad"; onClick?: () => void }) {
  const color = t === "ok" ? "text-ok" : t === "warn" ? "text-warn" : t === "bad" ? "text-bad" : "";
  return (
    <button
      onClick={onClick}
      disabled={!onClick}
      className="group rounded-lg border border-line bg-panel p-4 text-left shadow-[var(--shadow-card)] transition enabled:hover:border-accent/50"
    >
      <div className="flex items-center justify-between text-xs text-muted">
        {label}
        {icon && <span className="grid size-7 place-items-center rounded-md bg-accent-soft text-accent">{icon}</span>}
      </div>
      <div className={`mt-2 text-2xl font-semibold tracking-tight ${color}`}>{value}</div>
      {hint && <div className="mt-1 text-xs text-faint">{hint}</div>}
    </button>
  );
}

export function Empty({ icon, title, children, action, compact }: { icon?: ReactNode; title: string; children?: ReactNode; action?: ReactNode; compact?: boolean }) {
  if (compact) {
    return (
      <div className="flex items-center gap-3 px-4 py-3 text-left">
        {icon && <div className="grid size-8 shrink-0 place-items-center rounded-full bg-accent-soft text-accent [&_svg]:size-4">{icon}</div>}
        <div className="min-w-0 flex-1">
          <div className="text-sm-dense font-medium">{title}</div>
          {children && <div className="text-xs text-muted">{children}</div>}
        </div>
        {action}
      </div>
    );
  }

  return (
    <div className="flex flex-col items-center px-6 py-12 text-center">
      {icon && <div className="mb-3 grid size-11 place-items-center rounded-full bg-accent-soft text-accent">{icon}</div>}
      <div className="font-medium">{title}</div>
      {children && <div className="mt-1 max-w-md text-muted">{children}</div>}
      {action && <div className="mt-4">{action}</div>}
    </div>
  );
}

/** Shown instead of a page the signed-in user's roles don't include. */
export function NoAccess() {
  return (
    <Empty icon={<Lock className="size-5" />} title="You don't have access to this page">
      Your roles don't include this area. Ask an administrator to grant you a role that does, or pick a page from the navigation.
    </Empty>
  );
}
export function ErrorNote({ error }: { error: unknown }) {
  if (!error) return null;
  return <p className="m-3 rounded-md bg-bad-soft px-3 py-2 text-bad">{errorText(error)}</p>;
}

/** Class of an underlined tab trigger (Radix `Tabs.Trigger` or a button with `data-state`). */
export const tabTrigger =
  "press -mb-px flex shrink-0 items-center gap-1.5 border-b-2 border-transparent px-3 py-2 text-sm-dense whitespace-nowrap text-muted hover:text-fg focus-visible:outline-2 focus-visible:outline-accent data-[state=active]:border-accent data-[state=active]:font-medium data-[state=active]:text-fg";

/** Fades its content in when `k` changes: wrap tab panels, view switches and loaded content. */
export function FadeSwitch({ k, children, className = "" }: { k: string; children: ReactNode; className?: string }) {
  return (
    <div key={k} className={`fade-in ${className}`}>
      {children}
    </div>
  );
}

export function Skeleton({ rows = 4 }: { rows?: number }) {
  return (
    <div className="space-y-2 p-4" aria-busy>
      {Array.from({ length: rows }, (_, i) => (
        <div key={i} className="h-8 animate-pulse rounded bg-panel-2" />
      ))}
    </div>
  );
}

/**
 * A thin progress or usage bar. `value` is a percentage (clamped to 0-100);
 * `bar` is the fill's colour class; `className` sizes the track. Other props
 * (title, role, aria-*) go on the track.
 */
export function Meter({ value, bar = "bg-accent", className = "", ...rest }: { value: number; bar?: string; className?: string } & Omit<HTMLAttributes<HTMLDivElement>, "children">) {
  return (
    <div className={`overflow-hidden rounded-full bg-panel-2 ${className}`} {...rest}>
      <div className={`h-full rounded-full ${bar}`} style={{ width: `${Math.max(0, Math.min(100, value))}%` }} />
    </div>
  );
}
